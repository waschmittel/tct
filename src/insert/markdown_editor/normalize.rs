//! Whole-text normalization, run on every save and when paste mode ends.

use tui_textarea::TextArea;

use super::NEST_INDENT;
use super::lists::{Marker, indent_chars, parse_marker, renumber_all};
use crate::insert::table_edit;
use crate::insert::text_area_input::jump;

/// Normalize the whole text: reflow tables, snap list indentation to
/// `NEST_INDENT` levels, renumber ordered lists. Fenced code is left alone.
pub(super) fn normalize(ta: &mut TextArea<'static>) {
    let fenced = fenced_rows(ta.lines());
    table_edit::reformat_all(ta, &fenced);
    fix_list_indent(ta, &fenced);
    renumber_all(ta);
}

pub(super) use crate::code_fence::fenced_rows;

/// Rewrite the indent of list items to `NEST_INDENT` per nesting level,
/// whatever width the source used (2, 4, …).
fn fix_list_indent(ta: &mut TextArea<'static>, fenced: &[bool]) {
    let lines = ta.lines().to_vec();
    let (cr, cc) = ta.cursor();
    // Indents of the open nesting levels, outermost first.
    let mut levels: Vec<usize> = Vec::new();
    // (row, old indent, new indent)
    let mut edits = Vec::new();
    for (r, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if fenced.get(r).copied().unwrap_or(false) {
            levels.clear();
            continue;
        }
        let trimmed = line.trim_start();
        // No tabs: the buffer expands them on the way in (`crate::tabs`).
        let width = indent_chars(line);
        match parse_marker(trimmed) {
            Some((Marker::Bullet(_) | Marker::Numbered, _)) => {
                while levels.last().is_some_and(|&level| level > width) {
                    levels.pop();
                }
                if levels.last() != Some(&width) {
                    levels.push(width);
                }
                let new = (levels.len() - 1) * NEST_INDENT;
                if new != width {
                    edits.push((r, width, new));
                }
            }
            // Unindented text ends the list.
            _ if width == 0 => levels.clear(),
            _ => {}
        }
    }
    for (r, old, new) in edits {
        jump(ta, r, 0);
        ta.delete_str(old);
        ta.insert_str(" ".repeat(new));
    }
    // Keep the cursor on the same character.
    let lead = |l: &str| l.chars().take_while(|c| c.is_whitespace()).count();
    let col = match (lines.get(cr), ta.lines().get(cr)) {
        (Some(was), Some(now)) if cc >= lead(was) => cc - lead(was) + lead(now),
        _ => cc,
    };
    jump(ta, cr, col);
}
