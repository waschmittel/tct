//! Single-line text buffer with cursor — the editing primitive shared by
//! all line-editor insert handlers (card titles, list names, checklist
//! items, board names, label names).
//!
//! `cursor` is a byte offset on a grapheme cluster boundary: `Left`/`Right`
//! walk, `Backspace`/`Delete` remove whole clusters (`❤️`, `👍🏽`, a flag), as
//! the description editor does (ADR-0034) — a caret inside a cluster would
//! sit on a column ratatui does not draw it at.
//!
//! A bracketed paste arrives as one event, not as keys: [`LineInput::paste`]
//! inserts it as one line ([`single_line`]), never confirming midway.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::tabs;
use crate::text_units::{next_cluster, prev_cluster};

/// Single-line text buffer with cursor (byte offset on a cluster boundary).
pub struct LineInput {
    pub buffer: String,
    pub cursor: usize,
}

/// Higher-level event a [`LineInput`] handler should react to after the
/// generic key has been consumed by [`LineInput::handle_key`].
pub enum LineKey {
    /// Buffer was modified; otherwise no action needed.
    Edited,
    /// `Enter` pressed — caller should confirm.
    Confirm,
    /// `Esc` pressed — caller should cancel.
    Cancel,
    /// Key was unhandled at this level.
    Ignored,
}

impl LineInput {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            cursor: 0,
        }
    }

    pub fn with_initial(initial: &str) -> Self {
        Self {
            buffer: initial.to_string(),
            cursor: initial.len(),
        }
    }

    /// Process a single key event. Returns [`LineKey`] indicating whether
    /// the caller should confirm, cancel, or just keep editing.
    pub fn handle_key(&mut self, key: KeyEvent) -> LineKey {
        match key.code {
            KeyCode::Esc => LineKey::Cancel,
            KeyCode::Enter => LineKey::Confirm,
            KeyCode::Backspace => {
                if let Some(prev) = prev_cluster(&self.buffer, self.cursor) {
                    self.buffer.replace_range(prev..self.cursor, "");
                    self.cursor = prev;
                }
                LineKey::Edited
            }
            KeyCode::Delete if self.cursor < self.buffer.len() => {
                let next = next_cluster(&self.buffer, self.cursor);
                self.buffer.replace_range(self.cursor..next, "");
                LineKey::Edited
            }
            KeyCode::Left => {
                if let Some(prev) = prev_cluster(&self.buffer, self.cursor) {
                    self.cursor = prev;
                }
                LineKey::Edited
            }
            KeyCode::Right => {
                self.cursor = next_cluster(&self.buffer, self.cursor);
                LineKey::Edited
            }
            KeyCode::Home => {
                self.cursor = 0;
                LineKey::Edited
            }
            KeyCode::End => {
                self.cursor = self.buffer.len();
                LineKey::Edited
            }
            KeyCode::Char('u') if has_ctrl_or_cmd(key.modifiers) => {
                self.buffer.clear();
                self.cursor = 0;
                LineKey::Edited
            }
            KeyCode::Char('a') if has_ctrl_or_cmd(key.modifiers) => {
                self.cursor = 0;
                LineKey::Edited
            }
            KeyCode::Char('e') if has_ctrl_or_cmd(key.modifiers) => {
                self.cursor = self.buffer.len();
                LineKey::Edited
            }
            KeyCode::Char(c) => {
                self.buffer.insert(self.cursor, c);
                self.cursor += c.len_utf8();
                LineKey::Edited
            }
            _ => LineKey::Ignored,
        }
    }

    pub fn trimmed(&self) -> String {
        self.buffer.trim().to_string()
    }

    /// Insert pasted `text` at the cursor as [`single_line`] text; the caret
    /// lands behind it, snapped to the end of a cluster the paste joined.
    pub fn paste(&mut self, text: &str) {
        let column = tabs::columns(&self.buffer[..self.cursor]);
        let text = single_line(text, column);
        self.buffer.insert_str(self.cursor, &text);
        self.cursor = self.snap(self.cursor + text.len());
    }

    /// `at`, or the end of the cluster it falls inside.
    fn snap(&self, at: usize) -> usize {
        if at == self.buffer.len() {
            return at;
        }
        let next = next_cluster(&self.buffer, at);
        if prev_cluster(&self.buffer, next) == Some(at) {
            at
        } else {
            next
        }
    }
}

/// Pasted `text` as one line, starting at display column `column`: each line
/// break, with the whitespace around it, becomes one space (none at either
/// end), tabs expand to their stops (a name never holds a tab, ADR-0030) and
/// other control characters are dropped.
pub fn single_line(text: &str, column: usize) -> String {
    let lines: Vec<&str> = text.split(['\r', '\n']).collect();
    let last = lines.len() - 1;
    let joined = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let line = if i > 0 { line.trim_start() } else { line };
            if i < last { line.trim_end() } else { line }
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    tabs::expand_from(&joined, column)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// Returns true if either Ctrl or macOS Cmd (Super) is held.
pub fn has_ctrl_or_cmd(modifiers: KeyModifiers) -> bool {
    modifiers.contains(KeyModifiers::CONTROL) || modifiers.contains(KeyModifiers::SUPER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    #[test]
    fn single_line_joins_lines_and_cleans_control_chars() {
        for (pasted, expected) in [
            ("plain", "plain"),
            ("  spaced  ", "  spaced  "),
            ("title\n", "title"),
            ("\r\n\ntitle\r\n", "title"),
            ("a\nb", "a b"),
            ("a  \r\n\r\n   b", "a b"),
            ("a\rb", "a b"),
            (" a \n b ", " a b "),
            ("\n \n", ""),
            ("a\tb", "a   b"),
            ("\u{1b}[31mred\u{1b}[0m", "[31mred[0m"),
            ("bell\u{7}\u{0}", "bell"),
            ("❤\u{fe0f}\t日", "❤\u{fe0f}  日"),
        ] {
            assert_eq!(single_line(pasted, 0), expected, "{pasted:?}");
        }
        // Tabs reach the stop of the column the paste lands at.
        assert_eq!(single_line("\tx", 1), "   x");
        assert_eq!(single_line("ab\tc", 1), "ab c");
    }

    #[test]
    fn paste_inserts_at_the_cursor() {
        let mut l = LineInput::with_initial("ab");
        l.handle_key(k(KeyCode::Left));
        l.paste("X\nY");
        assert_eq!((l.buffer.as_str(), l.cursor), ("aX Yb", 4));

        let mut l = LineInput::new();
        l.paste("Ä title\n");
        assert_eq!((l.buffer.as_str(), l.cursor), ("Ä title", 8));

        // An empty (or all-whitespace-lines) paste changes nothing.
        let mut l = LineInput::with_initial("ab");
        l.paste("\r\n");
        assert_eq!((l.buffer.as_str(), l.cursor), ("ab", 2));
    }

    /// A paste that joins the cluster behind the cursor leaves the caret at
    /// the cluster's end, never inside it.
    #[test]
    fn paste_never_leaves_the_caret_inside_a_cluster() {
        let mut l = LineInput::with_initial("👨👩x");
        l.handle_key(k(KeyCode::Left));
        l.handle_key(k(KeyCode::Left));
        l.paste("\u{200d}");
        assert_eq!(l.buffer, "👨\u{200d}👩x");
        assert_eq!(l.cursor, "👨\u{200d}👩".len());

        let mut l = LineInput::with_initial("e");
        l.paste("\u{301}");
        assert_eq!((l.buffer.as_str(), l.cursor), ("e\u{301}", 3));
    }

    #[test]
    fn umlaut_insertion_keeps_cursor_on_char_boundary() {
        let mut l = LineInput::new();
        l.handle_key(k(KeyCode::Char('ä')));
        l.handle_key(k(KeyCode::Char('b')));
        assert_eq!(l.buffer, "äb");
        // 2 bytes for 'ä' + 1 byte for 'b'.
        assert_eq!(l.cursor, 3);
    }

    #[test]
    fn utf8_backspace_left_right_delete() {
        let mut l = LineInput::with_initial("äöü");
        assert_eq!(l.cursor, 6);

        l.handle_key(k(KeyCode::Backspace));
        assert_eq!(l.buffer, "äö");
        assert_eq!(l.cursor, 4);

        l.handle_key(k(KeyCode::Left));
        assert_eq!(l.cursor, 2);

        l.handle_key(k(KeyCode::Delete));
        assert_eq!(l.buffer, "ä");
        assert_eq!(l.cursor, 2);

        l.handle_key(k(KeyCode::Left));
        assert_eq!(l.cursor, 0);

        l.handle_key(k(KeyCode::Right));
        assert_eq!(l.cursor, 2);

        l.handle_key(k(KeyCode::Backspace));
        assert_eq!(l.buffer, "");
        assert_eq!(l.cursor, 0);
    }

    /// The caret steps over, and deletes, whole grapheme clusters.
    #[test]
    fn keys_act_on_whole_clusters() {
        for g in [
            "❤\u{fe0f}",
            "👍\u{1f3fd}",
            "👨\u{200d}👩\u{200d}👧",
            "🇩🇪",
            "1\u{fe0f}\u{20e3}",
            "e\u{301}",
        ] {
            let text = format!("a{g}b");
            let mut l = LineInput::with_initial(&text);
            l.handle_key(k(KeyCode::Left));
            l.handle_key(k(KeyCode::Left));
            assert_eq!(l.cursor, 1, "{g:?}: Left over the cluster");
            l.handle_key(k(KeyCode::Right));
            assert_eq!(l.cursor, 1 + g.len(), "{g:?}: Right over the cluster");
            l.handle_key(k(KeyCode::Backspace));
            assert_eq!((l.buffer.as_str(), l.cursor), ("ab", 1), "{g:?}");

            let mut l = LineInput::with_initial(&text);
            l.handle_key(k(KeyCode::Home));
            l.handle_key(k(KeyCode::Right));
            l.handle_key(k(KeyCode::Delete));
            assert_eq!((l.buffer.as_str(), l.cursor), ("ab", 1), "{g:?}");
        }
    }
}
