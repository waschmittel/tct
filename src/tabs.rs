//! Tabs become spaces up to the next tab stop, the same everywhere: the
//! editor (typed Tab, opened and pasted text), the read view and the PDF.
//! Stops are every `TAB_WIDTH` display columns from the start of the line
//! (wide chars count two), as the editor's Tab key inserts them.

use unicode_width::UnicodeWidthChar;

/// Columns between tab stops. Also the editor's tab length (`TextAreaInput`).
pub const TAB_WIDTH: usize = 4;

/// `text` with every tab expanded; columns restart after each `\n`.
pub fn expand(text: &str) -> String {
    expand_from(text, 0)
}

/// Like [`expand`] for text that starts at display column `column` of its
/// first line (e.g. inserted in the middle of a line).
pub fn expand_from(text: &str, column: usize) -> String {
    if !text.contains('\t') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut col = column;
    for c in text.chars() {
        match c {
            '\t' => {
                let n = TAB_WIDTH - col % TAB_WIDTH;
                out.extend(std::iter::repeat_n(' ', n));
                col += n;
            }
            '\n' => {
                out.push(c);
                col = 0;
            }
            _ => {
                out.push(c);
                col += c.width().unwrap_or(0);
            }
        }
    }
    out
}

/// Display width of `text` (for the column a tab expansion starts at).
pub fn columns(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_reaches_the_next_stop() {
        assert_eq!(expand("\tx"), "    x");
        assert_eq!(expand("a\tx"), "a   x");
        assert_eq!(expand("abc\tx"), "abc x");
        assert_eq!(expand("abcd\tx"), "abcd    x");
        assert_eq!(expand("\t\tx"), "        x");
        assert_eq!(expand("a\tb\tc"), "a   b   c");
    }

    #[test]
    fn wide_chars_count_two_columns() {
        assert_eq!(expand("日\tx"), "日  x");
        assert_eq!(expand("日本\tx"), "日本    x");
        assert_eq!(expand("ä\tx"), "ä   x");
    }

    #[test]
    fn columns_restart_on_each_line() {
        assert_eq!(expand("ab\tc\n\td"), "ab  c\n    d");
        assert_eq!(expand("x\n"), "x\n");
    }

    #[test]
    fn expansion_can_start_mid_line() {
        assert_eq!(expand_from("\tx", 1), "   x");
        assert_eq!(expand_from("\tx\n\ty", 3), " x\n    y");
        assert_eq!(expand_from("ab", 7), "ab");
        assert_eq!(columns("a日\t"), 3);
    }

    #[test]
    fn text_without_tabs_is_unchanged() {
        assert_eq!(expand("plain  text"), "plain  text");
        assert_eq!(expand(""), "");
    }
}
