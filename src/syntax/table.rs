//! Pipe-table line syntax: which lines are table lines, where their cells
//! are, and what a delimiter row hints. The editor's table model
//! (`insert/table.rs`) and the parser read cells the same way through here.
//!
//! Only pipe tables with a leading `|` are recognised; pipes escaped as `\|`
//! do not split cells. Cell positions are char columns (the editor's unit).

use crate::text_units::CharCol;

/// Column alignment, as hinted by the delimiter row (`---`, `:--`, `:-:`, `--:`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

impl Align {
    /// The alignment cycle, most used first: no hint (left) → right → center →
    /// explicit left → no hint.
    pub(crate) fn next(self) -> Self {
        match self {
            Align::None => Align::Right,
            Align::Right => Align::Center,
            Align::Center => Align::Left,
            Align::Left => Align::None,
        }
    }

    fn from_hint(text: &str) -> Self {
        match (text.starts_with(':'), text.ends_with(':')) {
            (true, true) if text.len() > 1 => Align::Center,
            (true, _) => Align::Left,
            (false, true) => Align::Right,
            _ => Align::None,
        }
    }
}

/// A cell of a raw line: chars `start..end` sit between two pipes (`end` is the
/// closing pipe, or the line length); `text_start..text_end` is the trimmed text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawCell {
    pub start: CharCol,
    pub end: CharCol,
    pub text_start: CharCol,
    pub text_end: CharCol,
}

/// A line is part of a pipe table when its first non-blank character is `|`.
pub fn is_table_line(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

/// Split a line into cells on unescaped pipes.
pub fn split_cells(line: &str) -> Vec<RawCell> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = chars.iter().take_while(|c| c.is_whitespace()).count();
    if chars.get(i) == Some(&'|') {
        i += 1;
    }
    let cell = |start: usize, end: usize| {
        let inner = &chars[start..end];
        let lead = inner.iter().take_while(|c| c.is_whitespace()).count();
        let trail = inner.iter().rev().take_while(|c| c.is_whitespace()).count();
        let (text_start, text_end) = if lead == inner.len() {
            (start, start)
        } else {
            (start + lead, end - trail)
        };
        RawCell {
            start: CharCol::new(start),
            end: CharCol::new(end),
            text_start: CharCol::new(text_start),
            text_end: CharCol::new(text_end),
        }
    };
    let mut cells = Vec::new();
    let mut start = i;
    while i < chars.len() {
        match chars[i] {
            // An escaped char (`\|`) never splits.
            '\\' => i += 1,
            '|' => {
                cells.push(cell(start, i));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if chars[start.min(chars.len())..]
        .iter()
        .any(|c| !c.is_whitespace())
    {
        cells.push(cell(start, chars.len()));
    }
    cells
}

/// The trimmed text of `cell`.
pub fn cell_text(line: &str, cell: &RawCell) -> String {
    line[cell.text_start.byte_in(line)..cell.text_end.byte_in(line)].to_string()
}

/// A delimiter row consists of `-` and `:` cells with at least one `-`. An
/// emptied cell is tolerated so the table survives while its hint is retyped.
pub fn delimiter_aligns(line: &str) -> Option<Vec<Align>> {
    if !is_table_line(line) {
        return None;
    }
    let hints: Vec<String> = split_cells(line)
        .iter()
        .map(|c| cell_text(line, c))
        .collect();
    let valid = !hints.is_empty()
        && hints
            .iter()
            .all(|h| h.chars().all(|c| c == '-' || c == ':'))
        && hints.iter().any(|h| h.contains('-'));
    valid.then(|| hints.iter().map(|h| Align::from_hint(h)).collect())
}

/// Byte offsets of the unescaped pipes of a table line (the ones that split
/// cells, as in [`split_cells`]).
pub fn pipe_offsets(line: &str) -> Vec<usize> {
    let mut pipes = Vec::new();
    let mut chars = line.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '|' => pipes.push(i),
            _ => {}
        }
    }
    pipes
}

/// A table whose top-left cell is empty is a *matrix*: its labels sit on the
/// left as well as on top (ADR-0013).
pub fn is_matrix_header(header: &str) -> bool {
    split_cells(header)
        .first()
        .is_none_or(|c| c.text_start == c.text_end)
}
