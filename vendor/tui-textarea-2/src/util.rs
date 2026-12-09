use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation as _};

pub fn spaces(size: u8) -> &'static str {
    const SPACES: &str = "                                                                                                                                                                                                                                                                ";
    &SPACES[..size as usize]
}

pub fn num_digits(i: usize) -> u8 {
    if i == 0 { 1 } else { i.ilog10() as u8 + 1 }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pos {
    pub row: usize,
    pub col: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(row: usize, col: usize, offset: usize) -> Self {
        Self { row, col, offset }
    }
}

/// TCT patch: the cells ratatui draws grapheme cluster `g` in (`CellWidth`, as `Buffer`
/// and `Span` measure it); a cluster holding a control char is not drawn at all. Widths
/// are per cluster, never per char: `❤️` takes two cells, its chars one and none.
pub(crate) fn cluster_width(g: &str) -> usize {
    use crate::ratatui::buffer::CellWidth as _;
    if g.contains(char::is_control) {
        0
    } else {
        usize::from(g.cell_width())
    }
}

/// TCT patch: the display width of `s`, summed per grapheme cluster.
pub(crate) fn str_width(s: &str) -> usize {
    s.graphemes(true).map(cluster_width).sum()
}

/// TCT patch: char column `col` of `line` moved onto a grapheme cluster boundary: to the
/// end of the cluster it is inside when `forward`, else to its start. A cursor inside a
/// cluster would split it into spans, which ratatui draws at other widths.
pub(crate) fn snap_to_cluster(line: &str, col: usize, forward: bool) -> usize {
    if line.is_ascii() {
        return col;
    }
    let mut start = 0;
    for g in line.graphemes(true) {
        let end = start + g.chars().count();
        if col < end {
            return if col == start || !forward { start } else { end };
        }
        start = end;
    }
    col
}

/// TCT patch: byte offset `at` of `line` moved onto a grapheme cluster boundary, to the
/// start of its cluster (`forward` false) or its end.
pub(crate) fn snap_byte_to_cluster(line: &str, at: usize, forward: bool) -> usize {
    if line.is_ascii() || at >= line.len() {
        return at.min(line.len());
    }
    let mut cursor = GraphemeCursor::new(at, line.len(), true);
    if cursor.is_boundary(line, 0).unwrap_or(true) {
        return at;
    }
    let to = if forward {
        cursor.next_boundary(line, 0)
    } else {
        cursor.prev_boundary(line, 0)
    };
    to.ok().flatten().unwrap_or(at)
}
