//! `Ctrl+B` / `Ctrl+E` in the description editor: toggle bold / italic.
//!
//! The emphasis of a text range is the run of `*` directly around it: one star
//! is italic, two bold, three both — so a toggle is an XOR on those bits. The
//! formatted text never includes leading or trailing whitespace, and inside a
//! table cell without a selection the whole cell is formatted.
//!
//! The line is a `Vec<char>`, so its indices are char columns; they become
//! [`CharCol`]s where they meet the textarea.

use tui_textarea::{CursorMove, TextArea};

use super::table_edit;
use crate::text_units::{CharCol, Cursor, Pos};

type Area = TextArea<'static>;

pub const ITALIC: usize = 1;
pub const BOLD: usize = 2;
/// The longest run of `*` that is emphasis: bold and italic at once.
const MAX_STARS: usize = BOLD | ITALIC;

/// Replace `from..to` of a line with `text`; `content` is where the formatted text starts afterwards.
#[derive(Debug, PartialEq, Eq)]
struct LineEdit {
    from: usize,
    to: usize,
    text: String,
    content: usize,
}

fn stars(n: usize) -> String {
    "*".repeat(n)
}

/// Length of the `*` run at the indices `range` walks (capped at `MAX_STARS`).
fn count_stars(chars: &[char], range: impl Iterator<Item = usize>) -> usize {
    range
        .take(MAX_STARS)
        .take_while(|&i| chars[i] == '*')
        .count()
}

/// Toggle `want` on the text `s..e` of `chars`, ignoring surrounding whitespace.
fn toggle_range(chars: &[char], s: usize, e: usize, want: usize) -> Option<LineEdit> {
    let (mut s, mut e) = (s, e);
    while s < e && chars[s].is_whitespace() {
        s += 1;
    }
    while e > s && chars[e - 1].is_whitespace() {
        e -= 1;
    }
    if s == e {
        return None;
    }
    // A selection that includes its own markers is treated as the text inside them.
    let lead = count_stars(chars, s..e);
    if lead < e - s {
        let own = lead.min(count_stars(chars, (s + lead..e).rev()));
        if own > 0 {
            s += own;
            e -= own;
        }
    }
    let n = if chars[s..e].contains(&'*') {
        0
    } else {
        let before = count_stars(chars, (0..s).rev());
        let after = count_stars(chars, e..chars.len());
        before.min(after)
    };
    let new = n ^ want;
    let content: String = chars[s..e].iter().collect();
    Some(LineEdit {
        from: s - n,
        to: e + n,
        text: format!("{0}{content}{0}", stars(new)),
        content: s - n + new,
    })
}

/// Content range of the emphasis span containing `col`, mirroring the read view's parser.
fn enclosing(chars: &[char], col: usize) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '*' {
            i += 1;
            continue;
        }
        let open = count_stars(chars, i..chars.len());
        // The closing run must be at least as long and leave content in between.
        let Some(close) =
            (i + open + 1..chars.len()).find(|&j| count_stars(chars, j..chars.len()) >= open)
        else {
            i += open;
            continue;
        };
        if (i..=close + open).contains(&col) {
            return Some((i + open, close));
        }
        i = close + open;
    }
    None
}

fn apply(ta: &mut Area, row: usize, edit: &LineEdit) {
    ta.cancel_selection();
    ta.jump(Pos::new(row, CharCol::new(edit.from)));
    ta.delete_chars(CharCol::new(edit.to - edit.from));
    ta.insert_str(&edit.text);
}

/// `chars` with `edit` applied.
fn edited(chars: &[char], edit: &LineEdit) -> String {
    let mut out: String = chars[..edit.from].iter().collect();
    out.push_str(&edit.text);
    out.extend(&chars[edit.to..]);
    out
}

fn toggle_text(text: &str, want: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let edit = toggle_range(&chars, 0, chars.len(), want)?;
    Some(edited(&chars, &edit))
}

/// Toggle bold (`BOLD`) or italic (`ITALIC`) at the cursor / on the selection.
pub fn toggle(ta: &mut Area, want: usize) {
    if let Some((start, end)) = ta.selection() {
        if start.row == end.row {
            let chars: Vec<char> = ta.lines()[start.row].chars().collect();
            let (s, e) = (start.col.get(), end.col.get().min(chars.len()));
            if let Some(edit) = toggle_range(&chars, s, e, want) {
                apply(ta, start.row, &edit);
            }
        } else {
            wrap_lines(ta, want);
        }
    } else if table_edit::map_cell_text(ta, |t| toggle_text(t, want)) {
        // `map_cell_text` has reformatted the table already.
        return;
    } else {
        toggle_at_cursor(ta, want);
    }
    table_edit::reformat_at_cursor(ta);
}

/// No selection: toggle the emphasis span around the cursor (the cursor stays
/// on its character), or insert an empty pair of markers to type into.
fn toggle_at_cursor(ta: &mut Area, want: usize) {
    let Pos { row, col } = ta.pos();
    let col = col.get();
    let chars: Vec<char> = ta.lines()[row].chars().collect();
    let edit = enclosing(&chars, col).and_then(|(start, end)| {
        toggle_range(&chars, start, end, want).map(|edit| (edit, start, end))
    });
    if let Some((edit, start, end)) = edit {
        apply(ta, row, &edit);
        let col = edit.content + col.clamp(start, end) - start;
        ta.jump(Pos::new(row, CharCol::new(col)));
    } else {
        let marks = stars(want);
        ta.insert_str(format!("{marks}{marks}"));
        for _ in 0..want {
            ta.move_cursor(CursorMove::Back);
        }
    }
}

/// Multi-line selection: wrap the whole text (minus outer whitespace) in markers.
fn wrap_lines(ta: &mut Area, want: usize) {
    ta.cut();
    let text = ta.yank_text().to_string();
    let trimmed = text.trim();
    let lead = &text[..text.len() - text.trim_start().len()];
    let trail = &text[lead.len() + trimmed.len()..];
    let marks = stars(want);
    ta.insert_str(format!("{lead}{marks}{trimmed}{marks}{trail}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, s: usize, e: usize, want: usize) -> String {
        let chars: Vec<char> = text.chars().collect();
        edited(&chars, &toggle_range(&chars, s, e, want).unwrap())
    }

    #[test]
    fn selection_excludes_surrounding_whitespace() {
        assert_eq!(
            run("one two three four", 3, 14, BOLD),
            "one **two three** four"
        );
    }

    #[test]
    fn selecting_formatted_text_removes_formatting() {
        assert_eq!(run("one **two** three", 6, 9, BOLD), "one two three");
        assert_eq!(run("one **two** three", 4, 11, BOLD), "one two three");
        assert_eq!(run("one *two* three", 4, 9, ITALIC), "one two three");
    }

    #[test]
    fn bold_and_italic_combine_and_separate() {
        assert_eq!(run("a **b** c", 4, 5, ITALIC), "a ***b*** c");
        assert_eq!(run("a ***b*** c", 5, 6, ITALIC), "a **b** c");
        assert_eq!(run("a ***b*** c", 5, 6, BOLD), "a *b* c");
    }

    #[test]
    fn cursor_in_formatted_text_finds_span() {
        let chars: Vec<char> = "a **bold** b".chars().collect();
        assert_eq!(enclosing(&chars, 6), Some((4, 8)));
        assert_eq!(enclosing(&chars, 0), None);
        let chars: Vec<char> = "x ***both*** y".chars().collect();
        assert_eq!(enclosing(&chars, 7), Some((5, 9)));
    }

    #[test]
    fn whole_text_toggle() {
        assert_eq!(toggle_text("cell", BOLD).unwrap(), "**cell**");
        assert_eq!(toggle_text("**cell**", BOLD).unwrap(), "cell");
        assert_eq!(toggle_text("**cell**", ITALIC).unwrap(), "***cell***");
    }
}
