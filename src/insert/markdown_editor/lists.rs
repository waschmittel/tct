//! Lists and quotes in the description editor: Enter continues (or ends) an
//! item, Tab / Shift+Tab nest and unnest, and numbered runs are renumbered.

use tui_textarea::{CursorMove, TextArea};

use super::NEST_INDENT;
use crate::syntax::line::{ListMarker, citation_marker_len, list_marker};
use crate::syntax::{Kind, Tree};
use crate::text_units::{CharCol, Cursor, Pos};

/// Enter outside a table: continue the list item or quote under the cursor
/// on a new line, or end the list / quote when the item is empty.
pub(super) fn handle_enter_in_list(textarea: &mut TextArea<'static>) {
    let Pos { row, col } = textarea.pos();

    if (row, col) == (0, CharCol::ZERO) {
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

    let indent = CharCol::indent(&current_line);
    // As it is: spaces for it would be as many chars but not as wide.
    let pad = &current_line[..current_line.len() - trimmed.len()];

    if let Some(marker_len) = citation_marker_len(trimmed) {
        let marker = &trimmed[..marker_len];
        let space = if marker.ends_with(' ') { "" } else { " " };
        continue_item(
            textarea,
            col,
            indent + CharCol::count(marker),
            &format!("{pad}{marker}{space}"),
        );
        return;
    }

    match list_marker(trimmed) {
        Some((ListMarker::Bullet(_), len)) => {
            let prefix = format!("{pad}{}", &trimmed[..len]);
            continue_item(textarea, col, CharCol::count(&prefix), &prefix);
        }
        Some((ListMarker::Numbered(_), len)) => {
            let marker_end = indent + CharCol::count(&trimmed[..len]);
            continue_item(textarea, col, marker_end, &format!("{pad}1. "));
            renumber_all(textarea);
            if col >= marker_end {
                // Right after the (possibly renumbered) marker of the new item.
                let new_row = row + 1;
                let new_col = textarea.lines().get(new_row).map_or(CharCol::ZERO, |l| {
                    let trimmed = l.trim_start();
                    let len = list_marker(trimmed).map_or(0, |(_, len)| len);
                    CharCol::of_byte(l, l.len() - trimmed.len() + len)
                });
                textarea.jump(Pos::new(new_row, new_col));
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

/// Enter on an item whose marker ends at `marker_end`: a cursor inside the
/// marker just pushes the item down a line; else the text behind the cursor
/// moves into a new item starting with `prefix`.
fn continue_item(
    textarea: &mut TextArea<'static>,
    col: CharCol,
    marker_end: CharCol,
    prefix: &str,
) {
    if col < marker_end {
        textarea.insert_newline();
    } else {
        split_line_for_new_item(textarea, col, prefix);
    }
}

/// `trimmed` starts with `<number>. `: the length of the number and its value.
fn numbered_prefix(trimmed: &str) -> Option<(CharCol, u64)> {
    match list_marker(trimmed)? {
        (ListMarker::Numbered(n), len) => Some((CharCol::count(&trimmed[..len - ". ".len()]), n)),
        _ => None,
    }
}

/// Break the current line at the cursor (`col`) and start the new line with
/// `prefix`, moving the text after the cursor into the new list item. Spaces
/// right after the cursor are dropped so the item text doesn't start with a gap.
fn split_line_for_new_item(textarea: &mut TextArea<'static>, col: CharCol, prefix: &str) {
    let row = textarea.pos().row;
    let leading_spaces = textarea
        .lines()
        .get(row)
        .map(|l| l.chars().skip(col.get()).take_while(|c| *c == ' ').count())
        .unwrap_or(0);
    if leading_spaces > 0 {
        textarea.delete_chars(CharCol::new(leading_spaces));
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
    let Pos { row, col } = textarea.pos();
    let Some(line) = textarea.lines().get(row).cloned() else {
        return false;
    };
    let trimmed = line.trim_start();
    let indent = CharCol::indent(&line);
    let Some((current, old_marker_len)) = parse_marker(trimmed).filter(|_| !in_code(textarea, row))
    else {
        return false;
    };

    if !nest && indent == CharCol::ZERO {
        unnest_top_level(
            textarea,
            Pos::new(row, col),
            trimmed,
            current,
            old_marker_len,
        );
        return true;
    }

    let level = indent.get() / NEST_INDENT.get();
    let new_indent = if nest {
        CharCol::new((level + 1) * NEST_INDENT.get())
    } else {
        CharCol::new(indent.get().saturating_sub(1) / NEST_INDENT.get() * NEST_INDENT.get())
    };

    textarea.jump(Pos::line_start(row));
    if indent > CharCol::ZERO {
        textarea.delete_chars(indent);
    }
    if new_indent > CharCol::ZERO {
        textarea.insert_str(" ".repeat(new_indent.get()));
    }

    let sibling = sibling_marker(textarea.lines(), row, new_indent);
    let mut new_marker_len = old_marker_len;
    if let Some(marker) = continued_marker(current, sibling, nest) {
        textarea.jump(Pos::new(row, new_indent));
        textarea.delete_chars(old_marker_len);
        new_marker_len = CharCol::count(&marker);
        textarea.insert_str(marker);
    }

    let len_before_renumber = textarea.line_end(row);
    renumber_all(textarea);
    let new_line_len = textarea.line_end(row);

    // Keep the cursor on the same character: shift for the indent change, the
    // marker rewrite (if the cursor was past the marker) and renumbering.
    let target_col = if col >= indent + old_marker_len {
        (col + new_indent + new_marker_len + new_line_len)
            .saturating_sub(indent + old_marker_len + len_before_renumber)
    } else if col >= indent {
        new_indent + (col - indent)
    } else {
        (col + new_indent).saturating_sub(indent)
    };
    textarea.jump(Pos::new(row, target_col.min(new_line_len)));
    true
}

/// Shift+Tab on an unindented item: a nested citation (`>> `, `> > `) drops one
/// level; anything else loses its marker and becomes a plain line. The cursor
/// stays on the same character.
fn unnest_top_level(
    textarea: &mut TextArea<'static>,
    Pos { row, col }: Pos,
    trimmed: &str,
    kind: Marker,
    marker_len: CharCol,
) {
    if kind == Marker::Citation {
        let marker = &trimmed[..marker_len.byte_in(trimmed)];
        if marker.chars().filter(|&c| c == '>').count() > 1 {
            let removed = CharCol::new(if marker.starts_with("> ") { 2 } else { 1 });
            textarea.jump(Pos::line_start(row));
            textarea.delete_chars(removed);
            let target_col = col.saturating_sub(removed).min(textarea.line_end(row));
            textarea.jump(Pos::new(row, target_col));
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
    textarea.jump(Pos::line_start(row));
    textarea.delete_chars(marker_len);
    if let Some(n) = number {
        hand_over_number(textarea, row, n);
    }
    renumber_all(textarea);
    let target_col = col.saturating_sub(marker_len).min(textarea.line_end(row));
    textarea.jump(Pos::new(row, target_col));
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
        let line = &textarea.lines()[r];
        let digits = CharCol::of_byte(line, line.find('.').unwrap_or(0));
        textarea.jump(Pos::line_start(r));
        textarea.delete_chars(digits);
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
/// length. Besides the dialect's markers (`crate::syntax::line`), an item
/// being typed counts: a bare `-`, `*` or `12.` at the line end.
pub(super) fn parse_marker(trimmed: &str) -> Option<(Marker, CharCol)> {
    let (marker, bytes) = match list_marker(trimmed) {
        Some((ListMarker::Bullet(c), len)) => (Marker::Bullet(c), len),
        Some((ListMarker::Numbered(_), len)) => (Marker::Numbered, len),
        None if trimmed == "-" || trimmed == "*" => {
            (Marker::Bullet(trimmed.chars().next()?), trimmed.len())
        }
        None if trimmed
            .strip_suffix('.')
            .is_some_and(|s| s.parse::<u64>().is_ok()) =>
        {
            (Marker::Numbered, trimmed.len())
        }
        None => (Marker::Citation, citation_marker_len(trimmed)?),
    };
    Some((marker, CharCol::count(&trimmed[..bytes])))
}

/// Marker of the nearest list item above `row` at exactly `indent` (the list
/// an item at that indent would continue), skipping deeper (child) lines and
/// stopping at a blank, shallower or unrelated line.
fn sibling_marker(lines: &[String], row: usize, indent: CharCol) -> Option<Marker> {
    for line in lines[..row].iter().rev() {
        if line.trim().is_empty() {
            return None;
        }
        let trimmed = line.trim_start();
        let line_indent = CharCol::indent(line);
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
    let saved = textarea.pos();
    let tree = Tree::from_lines(&lines);

    // Open runs, outermost first: (indent, number the next item gets).
    let mut runs: Vec<(CharCol, u64)> = Vec::new();

    for (r, line) in lines.iter().enumerate() {
        if tree.in_code(r) || line.is_empty() {
            runs.clear();
            continue;
        }
        let indent = CharCol::indent(line);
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
            textarea.jump(Pos::new(r, indent));
            textarea.delete_chars(digits);
            textarea.insert_str(expected.to_string());
        }
    }

    textarea.jump(saved);
}

/// Tab / Shift+Tab with a selection: shift every selected line like a single
/// one — list items and citations nest/unnest, other non-blank lines (table rows
/// excepted) gain or lose up to `NEST_INDENT` leading spaces. The cursor's row
/// always counts, even at column 0; an anchor there does not. The selection
/// stays on the same text. Returns `false` (nothing done) without one.
pub(super) fn shift_selection(textarea: &mut TextArea<'static>, nest: bool) -> bool {
    let Some((start, end)) = textarea.selection() else {
        return false;
    };
    if start == end {
        // An empty selection is none; left active it would swallow the edit.
        textarea.cancel_selection();
        return false;
    }
    let cursor = textarea.pos();
    // The cursor's row always counts; an anchor at column 0 of a later row does not.
    let last = if end.col == CharCol::ZERO && end.row > start.row && cursor.row != end.row {
        end.row - 1
    } else {
        end.row
    };
    let anchor = if cursor == start { end } else { start };
    // Selection endpoints as movable positions, restored as anchor + cursor.
    let mut ends = [anchor, cursor];
    textarea.cancel_selection();

    // Shifting changes no line's kind: code stays code, tables stay tables.
    let tree = Tree::from_lines(textarea.lines());
    for row in start.row..=last {
        let line = textarea.lines()[row].clone();
        let trimmed = line.trim_start();
        let table = matches!(
            tree.kind(tree.row(row)),
            Kind::TableRow { .. } | Kind::DelimiterRow
        );
        if trimmed.is_empty() || table {
            continue;
        }
        let lens_before = ends.map(|end| textarea.line_end(end.row));
        let marker = parse_marker(trimmed).filter(|_| !tree.in_code(row));
        let prefix = marker.map_or(CharCol::ZERO, |(_, len)| CharCol::indent(&line) + len);
        textarea.jump(Pos::line_start(row));
        if marker.is_some() {
            shift_list_item(textarea, nest);
        } else if nest {
            textarea.insert_str(" ".repeat(NEST_INDENT.get()));
        } else {
            let n = line
                .chars()
                .take(NEST_INDENT.get())
                .take_while(|c| *c == ' ')
                .count();
            textarea.delete_chars(CharCol::new(n));
        }
        // Follow the edit: columns behind the changed prefix move with the text.
        for (end, before) in ends.iter_mut().zip(lens_before) {
            let new = textarea.line_end(end.row);
            let one = CharCol::new(1);
            let guard = if end.row == row { prefix.max(one) } else { one };
            if end.col >= guard {
                end.col = (end.col + new).saturating_sub(before);
            }
            end.col = end.col.min(new);
        }
    }

    let [anchor, cursor] = ends;
    textarea.jump(anchor);
    textarea.start_selection();
    textarea.jump(cursor);
    true
}
