//! Table editing inside the description textarea: live reformatting while
//! typing, cell navigation on Tab/Enter, and structural edits (rows, columns,
//! alignment). The table model itself lives in `table.rs`.
//!
//! Every operation here is one undo step; typing in one cell within a short
//! time joins into a single step.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tui_textarea::TextArea;

use super::table::{Edit, Table, is_table_line, line_of_row, locate, row_of_line, split_cells};
use super::text_area_input::jump;
use crate::syntax::{Kind, NodeId, Tree};

type Area = TextArea<'static>;

/// Cursor offset meaning "end of the cell text".
const END: usize = usize::MAX;

/// Hint shown while the `Ctrl+T` chord waits for its key.
pub const CHORD_HINT: &str = "Table: r/c add row/column after, R/C before, x/X delete row/column, arrows swap, a align, t transpose matrix, T delete table";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOp {
    InsertRowAfter,
    InsertRowBefore,
    InsertColAfter,
    InsertColBefore,
    DeleteRow,
    DeleteCol,
    DeleteTable,
    SwapRowUp,
    SwapRowDown,
    SwapColLeft,
    SwapColRight,
    CycleAlign,
    Transpose,
}

/// The key that follows `Ctrl+T` inside a table.
pub fn chord_op(key: KeyEvent) -> Option<TableOp> {
    Some(match key.code {
        KeyCode::Char('r') => TableOp::InsertRowAfter,
        KeyCode::Char('R') => TableOp::InsertRowBefore,
        KeyCode::Char('c') => TableOp::InsertColAfter,
        KeyCode::Char('C') => TableOp::InsertColBefore,
        KeyCode::Char('x') => TableOp::DeleteRow,
        KeyCode::Char('X') => TableOp::DeleteCol,
        KeyCode::Char('T') => TableOp::DeleteTable,
        KeyCode::Char('t') => TableOp::Transpose,
        KeyCode::Char('a') => TableOp::CycleAlign,
        KeyCode::Up => TableOp::SwapRowUp,
        KeyCode::Down => TableOp::SwapRowDown,
        KeyCode::Left => TableOp::SwapColLeft,
        KeyCode::Right => TableOp::SwapColRight,
        _ => return None,
    })
}

/// Direct shortcuts: `Alt+arrows` swap, `Alt+Shift+arrows` add/delete.
pub fn alt_op(key: KeyEvent) -> Option<TableOp> {
    let m = key.modifiers;
    if !m.contains(KeyModifiers::ALT) || m.contains(KeyModifiers::CONTROL) {
        return None;
    }
    let add_delete = m.contains(KeyModifiers::SHIFT);
    Some(match (key.code, add_delete) {
        (KeyCode::Right, true) => TableOp::InsertColAfter,
        (KeyCode::Down, true) => TableOp::InsertRowAfter,
        (KeyCode::Left, true) => TableOp::DeleteCol,
        (KeyCode::Up, true) => TableOp::DeleteRow,
        (KeyCode::Left, false) => TableOp::SwapColLeft,
        (KeyCode::Right, false) => TableOp::SwapColRight,
        (KeyCode::Up, false) => TableOp::SwapRowUp,
        (KeyCode::Down, false) => TableOp::SwapRowDown,
        (KeyCode::Char('a' | 'A'), _) => TableOp::CycleAlign,
        _ => return None,
    })
}

/// Run `f` as one undo step (`key` lets repeated edits of one kind join).
pub(crate) fn grouped<R>(ta: &mut Area, key: Option<u64>, f: impl FnOnce(&mut Area) -> R) -> R {
    ta.break_undo_run();
    let mark = ta.undo_mark();
    let result = f(ta);
    ta.undo_group_since(mark, key);
    result
}

/// Inclusive line range of a table.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
}

/// The table containing `row` (the syntax tree's: none in code or `>>>` quotes).
fn span_at(lines: &[String], row: usize) -> Option<Span> {
    let tree = Tree::from_lines(lines);
    if row >= tree.row_count() {
        return None;
    }
    let table = tree.enclosing(row, |k| matches!(k, Kind::Table { .. }))?;
    Some(span_of(&tree, table))
}

fn span_of(tree: &Tree, table: NodeId) -> Span {
    let rows = tree.rows_of(table);
    Span {
        start: rows.start,
        end: rows.end - 1,
    }
}

/// A table with the cursor in it.
struct Context {
    span: Span,
    table: Table,
    /// Line within the table (0 header, 1 delimiter, 2.. body rows).
    line: usize,
    cell: usize,
    /// Cursor offset into the cell text; beyond it counts spaces typed after the text.
    off: usize,
}

impl Context {
    fn row(&self) -> usize {
        row_of_line(self.line)
    }
}

fn context(ta: &Area) -> Option<Context> {
    let (row, col) = ta.cursor();
    let lines = ta.lines();
    let span = span_at(lines, row)?;
    let table = Table::parse(&lines[span.start..=span.end])?;
    let line = row - span.start;
    let (cell, off) = locate(&lines[row], col);
    let off = if line == 1 { 0 } else { off };
    Some(Context {
        span,
        cell: cell.min(table.cols() - 1),
        table,
        line,
        off,
    })
}

pub(crate) fn in_table(ta: &Area) -> bool {
    span_at(ta.lines(), ta.cursor().0).is_some()
}

/// Identifies the cell under the cursor, to join typing in it into one undo step.
pub(crate) fn cell_key(ta: &Area) -> Option<u64> {
    /// Packs (table start, line, cell) into one number, distinct while a
    /// table has fewer lines and cells than this.
    const RADIX: usize = 4096;
    let ctx = context(ta)?;
    Some(((ctx.span.start * RADIX + ctx.line) * RADIX + ctx.cell) as u64)
}

/// Before typing a character: a cursor outside the row's pipes (after the closing
/// one, or in front of the opening one) would add a cell or break the row, so it
/// moves into the nearest cell's text.
pub(crate) fn snap_into_row(ta: &mut Area) {
    let (row, col) = ta.cursor();
    let lines = ta.lines();
    if span_at(lines, row).is_none() {
        return;
    }
    let line = &lines[row];
    let cells = split_cells(line);
    let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
        return;
    };
    let closed = line.chars().nth(last.end) == Some('|');
    let target = if col < first.start {
        first.text_start
    } else if closed && col > last.end {
        last.text_end
    } else {
        return;
    };
    jump(ta, row, target);
}

/// Where `put` leaves the cursor: a line within the table, a cell, an offset
/// into the cell text.
struct Target {
    line: usize,
    cell: usize,
    off: usize,
}

impl Target {
    /// Behind the text of `cell` on `line`.
    fn cell_end(line: usize, cell: usize) -> Self {
        Target {
            line,
            cell,
            off: END,
        }
    }
}

/// Replace the lines of `span` with the rendering of `table` and put the cursor
/// at `target`. Returns the table's new extent.
fn put(ta: &mut Area, span: Span, table: &Table, target: Target) -> Span {
    let rendered = table.render();
    replace_lines(ta, span, &rendered.lines);
    let new_span = Span {
        start: span.start,
        end: span.start + rendered.lines.len() - 1,
    };
    let starts = &rendered.text_starts[target.line];
    let cell = target.cell.min(starts.len() - 1);
    let text_len = if target.line == 1 {
        0
    } else {
        table.rows[row_of_line(target.line)][cell].chars().count()
    };
    let col = starts[cell] + target.off.min(text_len);
    jump(ta, new_span.start + target.line, col);
    new_span
}

/// Minimal textarea edit turning the lines of `span` into `new`.
fn replace_lines(ta: &mut Area, span: Span, new: &[String]) {
    let old: Vec<String> = ta.lines()[span.start..=span.end].to_vec();
    if old == new {
        return;
    }
    ta.cancel_selection();
    let max_shared = old.len().min(new.len());
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_shared - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    let at = span.start + prefix;
    let old_mid = &old[prefix..old.len() - suffix];
    let new_mid = &new[prefix..new.len() - suffix];
    if old_mid.len() == new_mid.len() {
        for (k, (o, n)) in old_mid.iter().zip(new_mid).enumerate() {
            if o != n {
                jump(ta, at + k, 0);
                ta.delete_str(o.chars().count());
                ta.insert_str(n);
            }
        }
    } else if !old_mid.is_empty() && !new_mid.is_empty() {
        let chars = old_mid.iter().map(|l| l.chars().count()).sum::<usize>() + old_mid.len() - 1;
        jump(ta, at, 0);
        ta.delete_str(chars);
        ta.insert_str(new_mid.join("\n"));
    } else {
        delete_lines(ta, at, old_mid);
        insert_lines(ta, at, new_mid);
    }
}

fn delete_lines(ta: &mut Area, at: usize, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let chars = lines.iter().map(|l| l.chars().count()).sum::<usize>() + lines.len();
    let total = ta.lines().len();
    if at + lines.len() < total {
        jump(ta, at, 0);
        ta.delete_str(chars);
    } else if at > 0 {
        // The lines end the text: take the line break in front of them instead.
        let prev_len = ta.lines()[at - 1].chars().count();
        jump(ta, at - 1, prev_len);
        ta.delete_str(chars);
    } else {
        // They are the whole text: one line (empty) must remain.
        jump(ta, 0, 0);
        ta.delete_str(chars - 1);
    }
}

fn insert_lines(ta: &mut Area, at: usize, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let text = lines.join("\n");
    let total = ta.lines().len();
    if at < total {
        jump(ta, at, 0);
        ta.insert_str(format!("{text}\n"));
    } else {
        let last_len = ta.lines()[total - 1].chars().count();
        jump(ta, total - 1, last_len);
        ta.insert_str(format!("\n{text}"));
    }
}

/// Reformat the table around the cursor, keeping the cursor on the same text.
/// Spaces typed after the cell text are kept while the cursor is in the cell.
/// Returns whether the cursor was in a table.
pub(crate) fn reformat_at_cursor(ta: &mut Area) -> bool {
    let Some(mut ctx) = context(ta) else {
        return false;
    };
    if ctx.line != 1 {
        let row = ctx.row();
        let text = &mut ctx.table.rows[row][ctx.cell];
        let len = text.chars().count();
        if ctx.off > len {
            text.push_str(&" ".repeat(ctx.off - len));
        }
    }
    put(
        ta,
        ctx.span,
        &ctx.table,
        Target {
            line: ctx.line,
            cell: ctx.cell,
            off: ctx.off,
        },
    );
    true
}

/// Reformat every table; the cursor stays on its text.
pub(crate) fn reformat_all(ta: &mut Area) {
    let cursor = ta.cursor();
    let tree = Tree::from_lines(ta.lines());
    let tables = tree
        .walk()
        .filter(|&id| matches!(tree.kind(id), Kind::Table { .. }));
    // Rendering keeps a table's line count, so the spans stay valid.
    let spans: Vec<Span> = tables.map(|id| span_of(&tree, id)).collect();
    for span in spans {
        // The cursor's table is reformatted last, by `reformat_at_cursor`,
        // which keeps the spaces typed after a cell's text.
        if (span.start..=span.end).contains(&cursor.0) {
            continue;
        }
        if let Some(table) = Table::parse(&ta.lines()[span.start..=span.end]) {
            replace_lines(ta, span, &table.render().lines);
        }
    }
    jump(ta, cursor.0, cursor.1);
    reformat_at_cursor(ta);
}

/// Rewrite the text of the cell under the cursor (not the delimiter row, not an
/// empty cell) with `f` and reformat. Returns whether it did.
pub(crate) fn map_cell_text(ta: &mut Area, f: impl FnOnce(&str) -> Option<String>) -> bool {
    let Some(mut ctx) = context(ta) else {
        return false;
    };
    if ctx.line == 1 {
        return false;
    }
    let row = ctx.row();
    let Some(new) = f(&ctx.table.rows[row][ctx.cell]) else {
        return false;
    };
    ctx.table.rows[row][ctx.cell] = new;
    put(
        ta,
        ctx.span,
        &ctx.table,
        Target::cell_end(ctx.line, ctx.cell),
    );
    true
}

/// Move the cursor out of the table, below it. Opens a text line when the
/// table ends the description (a blank line keeps following text out of the table).
fn leave_below(ta: &mut Area, span: Span) {
    if span.end + 1 < ta.lines().len() {
        jump(ta, span.end + 1, 0);
    } else {
        let len = ta.lines()[span.end].chars().count();
        jump(ta, span.end, len);
        ta.insert_newline();
        ta.insert_newline();
    }
}

/// Tab / Shift+Tab. Returns whether the cursor was in a table.
///
/// Tab in the last cell appends a row; Shift+Tab in the first cell leaves the
/// table upwards.
pub(crate) fn tab(ta: &mut Area, backwards: bool) -> bool {
    let Some(mut ctx) = context(ta) else {
        return false;
    };
    grouped(ta, None, |ta| {
        let (row, cell) = (ctx.row(), ctx.cell);
        let last_row = ctx.table.rows.len() - 1;
        let last_cell = ctx.table.cols() - 1;
        let (row, cell) = if backwards {
            match (row, cell) {
                (0, 0) => {
                    leave_above(ta, ctx.span, &ctx.table);
                    return;
                }
                (_, 0) => (row - 1, last_cell),
                _ => (row, cell - 1),
            }
        } else if cell < last_cell {
            (row, cell + 1)
        } else if row < last_row {
            (row + 1, 0)
        } else {
            ctx.table.insert_row(last_row, true);
            (last_row + 1, 0)
        };
        put(
            ta,
            ctx.span,
            &ctx.table,
            Target::cell_end(line_of_row(row), cell),
        );
    });
    true
}

/// Reformat the table and put the cursor at the end of the line above it (if any).
fn leave_above(ta: &mut Area, span: Span, table: &Table) {
    put(ta, span, table, Target::cell_end(0, 0));
    if span.start > 0 {
        let len = ta.lines()[span.start - 1].chars().count();
        jump(ta, span.start - 1, len);
    }
}

/// Enter: next row, same column; below the last row it leaves the table.
/// On a lone `| header |` line it turns the line into a table.
/// Returns whether it handled the key.
pub(crate) fn enter(ta: &mut Area) -> bool {
    let Some(ctx) = context(ta) else {
        return header_to_table(ta);
    };
    grouped(ta, None, |ta| {
        let row = ctx.row();
        if row + 1 < ctx.table.rows.len() {
            let below = Target::cell_end(line_of_row(row + 1), ctx.cell);
            put(ta, ctx.span, &ctx.table, below);
        } else {
            let here = Target::cell_end(ctx.line, ctx.cell);
            let span = put(ta, ctx.span, &ctx.table, here);
            leave_below(ta, span);
        }
    });
    true
}

/// A lone `| a | b |` line (no pipe line below) becomes the header of a new
/// table, cursor in its first body cell. Returns whether it did.
fn header_to_table(ta: &mut Area) -> bool {
    let (row, _) = ta.cursor();
    let lines = ta.lines();
    let tree = Tree::from_lines(lines);
    if tree.in_code(row) || tree.in_quote(row) {
        return false;
    }
    let line = &lines[row];
    let next_is_pipe = lines.get(row + 1).is_some_and(|l| is_table_line(l));
    if !is_table_line(line) || !line.trim_end().ends_with('|') || next_is_pipe {
        return false;
    }
    let cells = split_cells(line);
    if cells.is_empty() {
        return false;
    }
    let chars: Vec<char> = line.chars().collect();
    let header = cells
        .iter()
        .map(|c| chars[c.text_start..c.text_end].iter().collect::<String>())
        .collect();
    let indent: String = chars.iter().take_while(|c| c.is_whitespace()).collect();
    let table = Table::from_header(&indent, header);
    let first_body_cell = Target::cell_end(line_of_row(1), 0);
    grouped(ta, None, |ta| {
        put(
            ta,
            Span {
                start: row,
                end: row,
            },
            &table,
            first_body_cell,
        );
    });
    true
}

/// `Ctrl+T` outside a table: insert an empty 2x2 table at the cursor line,
/// separated from neighbouring text by blank lines.
pub(crate) fn insert_skeleton(ta: &mut Area) {
    grouped(ta, None, |ta| {
        let (row, _) = ta.cursor();
        let lines = ta.lines();
        let on_blank = lines[row].trim().is_empty();
        let text_follows = lines.get(row + 1).is_some_and(|l| !l.trim().is_empty());
        let rendered = Table::blank(2, 1).render();
        let mut text = rendered.lines.join("\n");
        if text_follows {
            text.push('\n');
        }
        let table_row = if on_blank {
            jump(ta, row, 0);
            row
        } else {
            jump(ta, row, lines[row].chars().count());
            text.insert_str(0, "\n\n");
            row + 2
        };
        ta.insert_str(text);
        jump(ta, table_row, rendered.text_starts[0][0]);
    });
}

/// Run a structural edit on the table at the cursor. Returns a message when the
/// edit is not possible.
pub(crate) fn run_op(ta: &mut Area, op: TableOp) -> Option<String> {
    let mut ctx = context(ta)?;
    grouped(ta, None, |ta| {
        let (row, cell) = (ctx.row(), ctx.cell);
        let t = &mut ctx.table;
        let (edit, moves_row) = match op {
            TableOp::InsertRowAfter => (t.insert_row(row, true), true),
            TableOp::InsertRowBefore => (t.insert_row(row, false), true),
            TableOp::DeleteRow => (t.delete_row(row), true),
            TableOp::SwapRowUp => (t.swap_row(row, false), true),
            TableOp::SwapRowDown => (t.swap_row(row, true), true),
            TableOp::InsertColAfter => (t.insert_col(cell, true), false),
            TableOp::InsertColBefore => (t.insert_col(cell, false), false),
            TableOp::DeleteCol => (t.delete_col(cell), false),
            TableOp::SwapColLeft => (t.swap_col(cell, false), false),
            TableOp::SwapColRight => (t.swap_col(cell, true), false),
            TableOp::CycleAlign => {
                t.cycle_align(cell);
                (Edit::Place(cell), false)
            }
            TableOp::Transpose => (t.transpose(), false),
            TableOp::DeleteTable => (Edit::Gone, false),
        };
        match edit {
            Edit::Refused(why) => Some(why.to_string()),
            Edit::Gone => {
                remove_table(ta, ctx.span);
                Some("Table deleted".to_string())
            }
            Edit::Place(n) => {
                let target = match (moves_row, op) {
                    (true, _) => Target::cell_end(line_of_row(n), cell),
                    // The cursor follows its cell to the mirrored position.
                    (false, TableOp::Transpose) => Target {
                        line: line_of_row(cell),
                        cell: row,
                        off: ctx.off,
                    },
                    (false, TableOp::CycleAlign) => Target {
                        line: ctx.line,
                        cell,
                        off: ctx.off,
                    },
                    (false, _) => Target::cell_end(ctx.line, n),
                };
                put(ta, ctx.span, &ctx.table, target);
                None
            }
        }
    })
}

fn remove_table(ta: &mut Area, span: Span) {
    replace_lines(ta, span, &[]);
    let row = span.start.min(ta.lines().len() - 1);
    jump(ta, row, 0);
}

#[cfg(test)]
mod tests;
