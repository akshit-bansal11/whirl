//! The state of a text field: what is in it, the caret and the selection. No drawing, and no key
//! names of a display system. Typed text arrives as a string that is already composed.
//!
//! The caret moves by character, not by what a person sees as one: a letter with a combining mark
//! or an emoji of several code points takes several steps. Left and Right are the order of the
//! text, which in right-to-left text is the other way on screen.

use std::ops::Range;

/// The keys a field or a control takes, whatever the display system calls them.
#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Enter,
    Space,
    Escape,
    /// A letter held with Ctrl.
    Letter(char),
}

/// What a key or typed text did. No `Debug`: the text is what the user typed.
#[derive(PartialEq)]
pub enum Edit {
    /// The text is as it was; the caret may have moved.
    None,
    Changed,
    /// Put this on the clipboard.
    Copy(String),
    /// Put this on the clipboard; the text has lost it.
    Cut(String),
    /// Read the clipboard and hand its text to [`TextField::insert`].
    Paste,
}

/// `caret` and `anchor` are places in `text`, in bytes, each between two characters.
pub struct TextField {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    /// The most characters that can be typed. 0 is no limit.
    limit: usize,
    multiline: bool,
}

/// What a word move tells apart: space, punctuation and the rest.
fn class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_ascii_punctuation() {
        1
    } else {
        2
    }
}

impl TextField {
    pub fn new(text: &str, limit: usize, lines: u32) -> Self {
        let mut field = Self {
            text: String::new(),
            caret: 0,
            anchor: 0,
            limit,
            multiline: lines > 1,
        };
        field.set(text);
        field.caret = field.text.len();
        field.anchor = field.caret;
        field
    }

    /// Takes the value the settings hold. Nothing moves when it is what the field shows.
    pub fn set(&mut self, value: &str) {
        let value = value.replace("\r\n", "\n");
        if value == self.text {
            return;
        }
        self.text = value;
        for place in [&mut self.caret, &mut self.anchor] {
            *place = self.text.floor_char_boundary(*place);
        }
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    fn selected(&self) -> Option<String> {
        let range = self.selection();
        (!range.is_empty()).then(|| self.text[range].to_owned())
    }

    /// Puts the caret at `at`, as a click does; `extend` keeps the other end of the selection.
    pub fn place(&mut self, at: usize, extend: bool) {
        self.caret = self.text.floor_char_boundary(at);
        if !extend {
            self.anchor = self.caret;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// The word around `at`, as a double click takes it.
    pub fn select_word(&mut self, at: usize) {
        let at = self.text.floor_char_boundary(at);
        let Some(kind) = self.text[at..]
            .chars()
            .next()
            .or_else(|| self.text[..at].chars().next_back())
            .map(class)
        else {
            return;
        };
        self.anchor = self.text[..at].trim_end_matches(|c| class(c) == kind).len();
        let rest = self.text[at..].trim_start_matches(|c| class(c) == kind);
        self.caret = self.text.len() - rest.len();
    }

    fn before(&self, at: usize, word: bool) -> usize {
        let head = &self.text[..at];
        if !word {
            return head.char_indices().next_back().map_or(0, |(i, _)| i);
        }
        let head = head.trim_end_matches(char::is_whitespace);
        let Some(kind) = head.chars().next_back().map(class) else {
            return 0;
        };
        head.trim_end_matches(|c| class(c) == kind).len()
    }

    fn after(&self, at: usize, word: bool) -> usize {
        let tail = &self.text[at..];
        let Some(first) = tail.chars().next() else {
            return at;
        };
        if !word {
            return at + first.len_utf8();
        }
        let rest = tail.trim_start_matches(|c| class(c) == class(first));
        self.text.len() - rest.trim_start_matches(char::is_whitespace).len()
    }

    /// Where the line that holds `at` starts and ends. Lines are those the text has, not those a
    /// narrow field wraps it into.
    fn line(&self, at: usize) -> Range<usize> {
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |i| at + i);
        start..end
    }

    /// The place one line up or down, as many characters in.
    fn across(&self, down: bool) -> usize {
        let line = self.line(self.caret);
        let column = self.text[line.start..self.caret].chars().count();
        let other = if down {
            if line.end == self.text.len() {
                return line.end;
            }
            self.line(line.end + 1)
        } else {
            if line.start == 0 {
                return 0;
            }
            self.line(line.start - 1)
        };
        let text = &self.text[other.clone()];
        let within = text.char_indices().nth(column);
        other.start + within.map_or(text.len(), |(i, _)| i)
    }

    /// Replaces the selection with `with`, as much of it as the limit allows.
    fn replace(&mut self, with: &str) -> Edit {
        let range = self.selection();
        let room = if self.limit == 0 {
            usize::MAX
        } else {
            let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
            self.limit.saturating_sub(kept)
        };
        let with: String = with.chars().take(room).collect();
        if with.is_empty() && range.is_empty() {
            return Edit::None;
        }
        self.caret = range.start + with.len();
        self.anchor = self.caret;
        self.text.replace_range(range, &with);
        Edit::Changed
    }

    /// Takes typed or pasted text. A field of one line takes no more than the first.
    pub fn insert(&mut self, typed: &str) -> Edit {
        let typed = typed.replace("\r\n", "\n").replace('\r', "\n");
        let typed = if self.multiline {
            typed.as_str()
        } else {
            typed.split('\n').next().unwrap_or_default()
        };
        let typed: String = typed
            .chars()
            .filter(|&c| c == '\n' || !c.is_control())
            .collect();
        // Nothing that can be shown does not take the selection away.
        if typed.is_empty() {
            return Edit::None;
        }
        self.replace(&typed)
    }

    fn remove(&mut self, to: usize) -> Edit {
        if self.selection().is_empty() {
            self.anchor = to;
        }
        self.replace("")
    }

    pub fn key(&mut self, key: Key, shift: bool, ctrl: bool) -> Edit {
        let range = self.selection();
        let to = match key {
            // Without Shift an arrow first ends the selection at its own side.
            Key::Left if !shift && !ctrl && !range.is_empty() => range.start,
            Key::Right if !shift && !ctrl && !range.is_empty() => range.end,
            Key::Left => self.before(self.caret, ctrl),
            Key::Right => self.after(self.caret, ctrl),
            Key::Home if ctrl => 0,
            Key::End if ctrl => self.text.len(),
            Key::Home => self.line(self.caret).start,
            Key::End => self.line(self.caret).end,
            Key::Up if self.multiline => self.across(false),
            Key::Down if self.multiline => self.across(true),
            Key::Backspace => return self.remove(self.before(self.caret, ctrl)),
            Key::Delete => return self.remove(self.after(self.caret, ctrl)),
            Key::Enter if self.multiline => return self.replace("\n"),
            Key::Letter('a') if ctrl => {
                self.select_all();
                return Edit::None;
            }
            Key::Letter('c') if ctrl => return self.selected().map_or(Edit::None, Edit::Copy),
            Key::Letter('x') if ctrl => {
                let Some(cut) = self.selected() else {
                    return Edit::None;
                };
                self.replace("");
                return Edit::Cut(cut);
            }
            Key::Letter('v') if ctrl => return Edit::Paste,
            _ => return Edit::None,
        };
        self.place(to, shift);
        Edit::None
    }
}

#[cfg(test)]
mod tests;
