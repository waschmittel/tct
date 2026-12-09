//! Lists and quotes in the description editor: Enter continues (or ends) an
//! item, Tab / Shift+Tab nest and unnest, and numbered runs are renumbered.

use tui_textarea::{CursorMove, TextArea};

use super::NEST_INDENT;
use crate::insert::text_area_input::jump;
use crate::syntax::line::{ListMarker, citation_marker_len, list_marker};
use crate::syntax::{Kind, Tree};

/// Leading whitespace in chars, the unit of cursor columns (`trim_start`
/// strips the same chars; a byte count would be off for e.g. U+00A0).
pub(super) fn indent_chars(line: &str) -> usize {
    line.chars().take_while(|c| c.is_whitespace()).count()
}

/// Enter outside a table: continue the list item or quote under the cursor
/// on a new line, or end the list / quote when the item is empty.
pub(super) fn handle_enter_in_list(textarea: &mut TextArea<'static>) {
    let (row, col) = textarea.cursor();

    if (row, col) == (0, 0) {
        textarea.insert_newline();
        textarea.move_cursor(CursorMove::Up);
        return;
    }
    if in_code(textarea, row) {
        textarea.insert_newline();
        return;
    }

    let current_line = textarea.lines().get(row).cloned().unwrap_or_default();
    let trimmed = current_line.trim_start();

    if is_empty_item(trimmed) {
        // Enter on an empty item ends the list: the marker goes, the line breaks.
        textarea.move_cursor(CursorMove::Head);
        textarea.delete_line_by_end();
        textarea.insert_newline();
        return;
    }

    let indent = indent_chars(&current_line);
    let pad = " ".repeat(indent);

    if let Some(marker_len) = citation_marker_len(trimmed) {
        let marker = &trimmed[..marker_len];
        let space = if marker.ends_with(' ') { "" } else { " " };
        continue_item(
            textarea,
            col,
            indent + marker_len,
            &format!("{pad}{marker}{space}"),
        );
        return;
    }

    match list_marker(trimmed) {
        Some((ListMarker::Bullet(_), len)) => {
            let prefix = format!("{pad}{}", &trimmed[..len]);
            continue_item(textarea, col, prefix.chars().count(), &prefix);
        }
        Some((ListMarker::Numbered(_), len)) => {
            let marker_end = indent + len;
            continue_item(textarea, col, marker_end, &format!("{pad}1. "));
            renumber_all(textarea);
            if col >= marker_end {
                // Right after the (possibly renumbered) marker of the new item.
                let new_row = row + 1;
                let new_col = textarea.lines().get(new_row).map_or(0, |l| {
                    let trimmed = l.trim_start();
                    let len = list_marker(trimmed).map_or(0, |(_, len)| len);
                    l[..l.len() - trimmed.len() + len].chars().count()
                });
                jump(textarea, new_row, new_col);
            }
        }
        None => textarea.insert_newline(),
    }
}

/// A list item or quote line with nothing behind its marker.
fn is_empty_item(trimmed: &str) -> bool {
    let bullet = matches!(trimmed, "-" | "*" | "- " | "* ");
    let numbered = trimmed
        .strip_suffix(". ")
        .or_else(|| trimmed.strip_suffix('.'))
        .is_some_and(|digits| digits.parse::<u64>().is_ok());
    let quote = citation_marker_len(trimmed).is_some_and(|len| trimmed[len..].trim().is_empty());
    bullet || numbered || quote
}

/// Enter on an item whose marker ends at char column `marker_end`: a cursor
/// inside the marker just pushes the item down a line; else the text behind
/// the cursor moves into a new item starting with `prefix`.
fn continue_item(textarea: &mut TextArea<'static>, col: usize, marker_end: usize, prefix: &str) {
    if col < marker_end {
        textarea.insert_newline();
    } else {
        split_line_for_new_item(textarea, col, prefix);
    }
}

/// `trimmed` starts with `<number>. `: the byte length of the number and its value.
fn numbered_prefix(trimmed: &str) -> Option<(usize, u64)> {
    match list_marker(trimmed)? {
        (ListMarker::Numbered(n), len) => Some((len - ". ".len(), n)),
        _ => None,
    }
}

/// Break the current line at the cursor (`col`) and start the new line with
/// `prefix`, moving the text after the cursor into the new list item. Spaces
/// right after the cursor are dropped so the item text doesn't start with a gap.
fn split_line_for_new_item(textarea: &mut TextArea<'static>, col: usize, prefix: &str) {
    let (row, _) = textarea.cursor();
    let leading_spaces = textarea
        .lines()
        .get(row)
        .map(|l| l.chars().skip(col).take_while(|c| *c == ' ').count())
        .unwrap_or(0);
    if leading_spaces > 0 {
        textarea.delete_str(leading_spaces);
    }
    textarea.insert_newline();
    textarea.insert_str(prefix);
}

/// Tab: nest the current list item or citation one level deeper. Returns `false` (and
/// does nothing) when the cursor line is not a list item or citation.
pub(super) fn handle_tab_nest(textarea: &mut TextArea<'static>) -> bool {
    shift_list_item(textarea, true)
}

/// Shift+Tab: move the current list item or citation one level up. Un-indenting a
/// top-level list item or citation converts it to a regular line.
pub(super) fn handle_shift_tab_unnest(textarea: &mut TextArea<'static>) {
    shift_list_item(textarea, false);
}

/// Shared nest/unnest logic. Re-indents the item to a proper multiple of
/// `NEST_INDENT` (never landing in between), then makes it continue the list it
/// lands in: if an item at the new indent exists (above, skipping deeper children),
/// the bullet character / numbered scheme is copied from it; numbers are fixed up
/// by `renumber_all`. Un-indenting a top-level list item or citation removes the
/// marker so the line is no longer a list item or citation.
/// The cursor stays on the same character. Returns whether the line was shiftable.
fn shift_list_item(textarea: &mut TextArea<'static>, nest: bool) -> bool {
    let (row, col) = textarea.cursor();
    let Some(line) = textarea.lines().get(row).cloned() else {
        return false;
    };
    let trimmed = line.trim_start();
    let indent = indent_chars(&line);
    let Some((current, old_marker_len)) = parse_marker(trimmed).filter(|_| !in_code(textarea, row))
    else {
        return false;
    };

    if !nest && indent == 0 {
        unnest_top_level(textarea, (row, col), trimmed, current, old_marker_len);
        return true;
    }

    let new_indent = if nest {
        (indent / NEST_INDENT + 1) * NEST_INDENT
    } else {
        (indent.saturating_sub(1) / NEST_INDENT) * NEST_INDENT
    };

    jump(textarea, row, 0);
    if indent > 0 {
        textarea.delete_str(indent);
    }
    if new_indent > 0 {
        textarea.insert_str(" ".repeat(new_indent));
    }

    let sibling = sibling_marker(textarea.lines(), row, new_indent);
    let mut new_marker_len = old_marker_len;
    if let Some(marker) = continued_marker(current, sibling, nest) {
        jump(textarea, row, new_indent);
        textarea.delete_str(old_marker_len);
        new_marker_len = marker.chars().count();
        textarea.insert_str(marker);
    }

    let len_before_renumber = line_chars(textarea, row);
    renumber_all(textarea);
    let new_line_len = line_chars(textarea, row);

    // Keep the cursor on the same character: shift for the indent change, the
    // marker rewrite (if the cursor was past the marker) and renumbering.
    let indent_delta = new_indent as isize - indent as isize;
    let target_col = if col >= indent + old_marker_len {
        col as isize
            + indent_delta
            + (new_marker_len as isize - old_marker_len as isize)
            + (new_line_len as isize - len_before_renumber as isize)
    } else if col >= indent {
        new_indent as isize + (col as isize - indent as isize)
    } else {
        col as isize + indent_delta
    };
    let target_col = (target_col.max(0) as usize).min(new_line_len);
    jump(textarea, row, target_col);
    true
}

/// Shift+Tab on an unindented item: a nested citation (`>> `, `> > `) drops one
/// level; anything else loses its marker and becomes a plain line. The cursor
/// stays on the same character.
fn unnest_top_level(
    textarea: &mut TextArea<'static>,
    (row, col): (usize, usize),
    trimmed: &str,
    kind: Marker,
    marker_len: usize,
) {
    if kind == Marker::Citation {
        let marker = &trimmed[..marker_len];
        if marker.chars().filter(|&c| c == '>').count() > 1 {
            let removed = if marker.starts_with("> ") { 2 } else { 1 };
            jump(textarea, row, 0);
            textarea.delete_str(removed);
            let target_col = col.saturating_sub(removed).min(line_chars(textarea, row));
            jump(textarea, row, target_col);
            return;
        }
    }

    let number = match kind {
        Marker::Numbered => trimmed
            .split('.')
            .next()
            .and_then(|n| n.parse::<u64>().ok()),
        _ => None,
    };
    jump(textarea, row, 0);
    textarea.delete_str(marker_len);
    if let Some(n) = number {
        hand_over_number(textarea, row, n);
    }
    renumber_all(textarea);
    let target_col = col
        .saturating_sub(marker_len)
        .min(line_chars(textarea, row));
    jump(textarea, row, target_col);
}

/// The marker an item of kind `current` takes when it lands next to `sibling`
/// (the item it now continues), or `None` when its own marker stays.
fn continued_marker(current: Marker, sibling: Option<Marker>, nest: bool) -> Option<String> {
    match (current, sibling) {
        (Marker::Bullet(c), Some(Marker::Bullet(p))) => (c != p).then(|| format!("{p} ")),
        (Marker::Numbered, Some(Marker::Bullet(p))) => Some(format!("{p} ")),
        (Marker::Bullet(_), Some(Marker::Numbered)) => Some("1. ".to_string()),
        // A nested numbered item starts at 1 unless renumbering finds a run to continue.
        (Marker::Numbered, _) => nest.then(|| "1. ".to_string()),
        _ => None,
    }
}

/// Is `row` code? There, list keys type plain text, as code shows no lists.
fn in_code(textarea: &TextArea<'static>, row: usize) -> bool {
    Tree::from_lines(textarea.lines()).in_code(row)
}

fn line_chars(textarea: &TextArea<'static>, row: usize) -> usize {
    textarea.lines().get(row).map_or(0, |l| l.chars().count())
}

/// The numbered item at `row` just stopped being one: the next numbered item at
/// the same level below it takes over its number `n`, so the remaining items
/// stay gapless (`renumber_all` then continues from it).
fn hand_over_number(textarea: &mut TextArea<'static>, row: usize, n: u64) {
    // The next line at the same level: children of the item that left are
    // skipped, a blank line ends the list.
    let next = textarea
        .lines()
        .iter()
        .enumerate()
        .skip(row + 1)
        .find(|(_, line)| {
            let trimmed = line.trim_start();
            trimmed.is_empty() || trimmed.len() == line.len()
        })
        .filter(|(_, line)| matches!(parse_marker(line.trim_start()), Some((Marker::Numbered, _))))
        .map(|(r, _)| r);
    if let Some(r) = next {
        let digits = textarea.lines()[r].find('.').unwrap_or(0);
        jump(textarea, r, 0);
        textarea.delete_str(digits);
        textarea.insert_str(n.to_string());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Marker {
    Bullet(char),
    Numbered,
    Citation,
}

/// Parse a list or citation marker at the start of `trimmed`: its kind and
/// length in chars. Besides the dialect's markers (`crate::syntax::line`),
/// an item being typed counts: a bare `-`, `*` or `12.` at the line end.
pub(super) fn parse_marker(trimmed: &str) -> Option<(Marker, usize)> {
    match list_marker(trimmed) {
        Some((ListMarker::Bullet(c), len)) => return Some((Marker::Bullet(c), len)),
        Some((ListMarker::Numbered(_), len)) => return Some((Marker::Numbered, len)),
        None => {}
    }
    if trimmed == "-" || trimmed == "*" {
        return Some((Marker::Bullet(trimmed.chars().next()?), 1));
    }
    if let Some(num_str) = trimmed
        .strip_suffix('.')
        .filter(|s| s.parse::<u64>().is_ok())
    {
        return Some((Marker::Numbered, num_str.chars().count() + 1));
    }
    if let Some(marker_len) = citation_marker_len(trimmed) {
        return Some((Marker::Citation, marker_len));
    }
    None
}

/// Marker of the nearest list item above `row` at exactly `indent` (the list
/// an item at that indent would continue), skipping deeper (child) lines and
/// stopping at a blank, shallower or unrelated line.
fn sibling_marker(lines: &[String], row: usize, indent: usize) -> Option<Marker> {
    for line in lines[..row].iter().rev() {
        if line.trim().is_empty() {
            return None;
        }
        let trimmed = line.trim_start();
        let line_indent = indent_chars(line);
        if line_indent > indent {
            continue;
        }
        if line_indent == indent {
            return parse_marker(trimmed).map(|(m, _)| m);
        }
        return None;
    }
    None
}

/// Renumber every numbered run outside fenced code. A run keeps the number it
/// starts at (as CommonMark does) and counts up consecutively; it ends at an
/// empty line, or at a line that is not a numbered item at its indent or less.
pub(super) fn renumber_all(textarea: &mut TextArea<'static>) {
    let lines = textarea.lines().to_vec();
    let saved = textarea.cursor();
    let tree = Tree::from_lines(&lines);

    // Open runs, outermost first: (indent, number the next item gets).
    let mut runs: Vec<(usize, u64)> = Vec::new();

    for (r, line) in lines.iter().enumerate() {
        if tree.in_code(r) || line.is_empty() {
            runs.clear();
            continue;
        }
        let indent = indent_chars(line);
        let item = matches!(
            tree.kind(tree.row(r)),
            Kind::ListItem(ListMarker::Numbered(_))
        );
        let Some((digits, n)) = numbered_prefix(line.trim_start()).filter(|_| item) else {
            while runs
                .last()
                .is_some_and(|&(run_indent, _)| run_indent >= indent)
            {
                runs.pop();
            }
            continue;
        };
        while runs
            .last()
            .is_some_and(|&(run_indent, _)| run_indent > indent)
        {
            runs.pop();
        }
        let expected = match runs.last_mut() {
            Some((run_indent, next)) if *run_indent == indent => {
                let expected = *next;
                *next += 1;
                expected
            }
            _ => {
                runs.push((indent, n + 1));
                n
            }
        };
        if expected != n {
            jump(textarea, r, indent);
            // The number is ASCII digits: its byte length is its char count.
            textarea.delete_str(digits);
            textarea.insert_str(expected.to_string());
        }
    }

    jump(textarea, saved.0, saved.1);
}

/// Tab / Shift+Tab with a selection: shift every selected line like a single
/// one — list items and citations nest/unnest, other non-blank lines (table rows
/// excepted) gain or lose up to `NEST_INDENT` leading spaces. The cursor's row
/// always counts, even at column 0; an anchor there does not. The selection
/// stays on the same text. Returns `false` (nothing done) without one.
pub(super) fn shift_selection(textarea: &mut TextArea<'static>, nest: bool) -> bool {
    let Some(((r0, c0), (r1, c1))) = textarea.selection_range() else {
        return false;
    };
    if (r0, c0) == (r1, c1) {
        // An empty selection is none; left active it would swallow the edit.
        textarea.cancel_selection();
        return false;
    }
    let cursor = textarea.cursor();
    // The cursor's row always counts; an anchor at column 0 of a later row does not.
    let last = if c1 == 0 && r1 > r0 && cursor.0 != r1 {
        r1 - 1
    } else {
        r1
    };
    let anchor = if cursor == (r0, c0) {
        (r1, c1)
    } else {
        (r0, c0)
    };
    // Selection endpoints as movable positions, restored as anchor + cursor.
    let mut ends = [anchor, cursor];
    textarea.cancel_selection();

    // Shifting changes no line's kind: code stays code, tables stay tables.
    let tree = Tree::from_lines(textarea.lines());
    for row in r0..=last {
        let line = textarea.lines()[row].clone();
        let trimmed = line.trim_start();
        let table = matches!(
            tree.kind(tree.row(row)),
            Kind::TableRow { .. } | Kind::DelimiterRow
        );
        if trimmed.is_empty() || table {
            continue;
        }
        let lens_before = ends.map(|(er, _)| line_chars(textarea, er));
        let marker = parse_marker(trimmed).filter(|_| !tree.in_code(row));
        let prefix = marker.map_or(0, |(_, len)| indent_chars(&line) + len);
        jump(textarea, row, 0);
        if marker.is_some() {
            shift_list_item(textarea, nest);
        } else if nest {
            textarea.insert_str(" ".repeat(NEST_INDENT));
        } else {
            let n = line
                .chars()
                .take(NEST_INDENT)
                .take_while(|c| *c == ' ')
                .count();
            textarea.delete_str(n);
        }
        // Follow the edit: columns behind the changed prefix move with the text.
        for ((er, ec), before) in ends.iter_mut().zip(lens_before) {
            let new = line_chars(textarea, *er);
            let guard = if *er == row { prefix.max(1) } else { 1 };
            if *ec >= guard {
                *ec = (*ec as isize + new as isize - before as isize).max(0) as usize;
            }
            *ec = (*ec).min(new);
        }
    }

    let [(ar, ac), (cr, cc)] = ends;
    jump(textarea, ar, ac);
    textarea.start_selection();
    jump(textarea, cr, cc);
    true
}
