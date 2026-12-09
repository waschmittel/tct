//! The textarea's cursor API in typed units. `tui-textarea-2` speaks
//! `(usize, usize)` (row, char column), `u16` jumps and char counts; this is
//! the only place that calls those methods (`clippy.toml` disallows them
//! elsewhere).
#![allow(clippy::disallowed_methods)]

use std::ops::Range;

use ratatui::style::Style;
use tui_textarea::{CursorMove, TextArea};

use super::{CharCol, Pos};

fn pos((row, col): (usize, usize)) -> Pos {
    Pos::new(row, CharCol::new(col))
}

pub trait Cursor {
    fn pos(&self) -> Pos;

    /// Move the cursor to `to`. The textarea clamps it to the text and, inside
    /// a grapheme cluster, onto the cluster's edge in the direction moved; a
    /// row or column past `u16::MAX` clamps too instead of wrapping.
    fn jump(&mut self, to: Pos);

    /// The selection, start before end.
    fn selection(&self) -> Option<(Pos, Pos)>;

    /// Delete `n` chars from the cursor on; a line break counts as one. An
    /// active selection is deleted instead (`TextArea::delete_str`).
    fn delete_chars(&mut self, n: CharCol);

    /// The length of `row` (0 when there is no such row).
    fn line_end(&self, row: usize) -> CharCol;

    /// Highlight `bytes` of `row`: unlike the cursor, `custom_highlight`
    /// counts bytes.
    fn highlight(&mut self, row: usize, bytes: Range<usize>, style: Style, priority: u8);
}

impl Cursor for TextArea<'_> {
    fn pos(&self) -> Pos {
        pos(self.cursor())
    }

    fn jump(&mut self, to: Pos) {
        let clamp = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        self.move_cursor(CursorMove::Jump(clamp(to.row), clamp(to.col.get())));
    }

    fn selection(&self) -> Option<(Pos, Pos)> {
        self.selection_range().map(|(a, b)| (pos(a), pos(b)))
    }

    fn delete_chars(&mut self, n: CharCol) {
        self.delete_str(n.get());
    }

    fn line_end(&self, row: usize) -> CharCol {
        self.lines()
            .get(row)
            .map_or(CharCol::ZERO, |l| CharCol::count(l))
    }

    fn highlight(&mut self, row: usize, bytes: Range<usize>, style: Style, priority: u8) {
        self.custom_highlight(((row, bytes.start), (row, bytes.end)), style, priority);
    }
}
