//! Whole-text normalization, run on every save and when paste mode ends.

use tui_textarea::TextArea;

use super::NEST_INDENT;
use super::lists::{Marker, parse_marker, renumber_all};
use crate::insert::table_edit;
use crate::syntax::Tree;
use crate::text_units::{CharCol, Cursor, Pos};

/// Normalize the whole text: reflow tables, snap list indentation to
/// `NEST_INDENT` levels, renumber ordered lists. Fenced code is left alone.
pub(super) fn normalize(ta: &mut TextArea<'static>) {
    table_edit::reformat_all(ta);
    fix_list_indent(ta);
    renumber_all(ta);
}

/// Rewrite the indent of list items to `NEST_INDENT` per nesting level,
/// whatever width the source used (2, 4, …).
fn fix_list_indent(ta: &mut TextArea<'static>) {
    let lines = ta.lines().to_vec();
    let tree = Tree::from_lines(&lines);
    let cursor = ta.pos();
    // Indents of the open nesting levels, outermost first.
    let mut levels: Vec<CharCol> = Vec::new();
    // (row, old indent, new indent)
    let mut edits = Vec::new();
    for (r, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if tree.in_code(r) {
            levels.clear();
            continue;
        }
        let trimmed = line.trim_start();
        // No tabs: the buffer expands them on the way in (`crate::tabs`).
        let width = CharCol::indent(line);
        match parse_marker(trimmed) {
            Some((Marker::Bullet(_) | Marker::Numbered, _)) => {
                while levels.last().is_some_and(|&level| level > width) {
                    levels.pop();
                }
                if levels.last() != Some(&width) {
                    levels.push(width);
                }
                let new = CharCol::new((levels.len() - 1) * NEST_INDENT.get());
                if new != width {
                    edits.push((r, width, new));
                }
            }
            // Unindented text ends the list.
            _ if width == CharCol::ZERO => levels.clear(),
            _ => {}
        }
    }
    for (r, old, new) in edits {
        ta.jump(Pos::line_start(r));
        ta.delete_chars(old);
        ta.insert_str(" ".repeat(new.get()));
    }
    // Keep the cursor on the same character.
    let Pos { row, col } = cursor;
    let col = match (lines.get(row), ta.lines().get(row)) {
        (Some(was), Some(now)) if col >= CharCol::indent(was) => {
            col - CharCol::indent(was) + CharCol::indent(now)
        }
        _ => col,
    };
    ta.jump(Pos::new(row, col));
}
