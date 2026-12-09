//! Text units (ADR-0034). A position in a line is counted in one of three
//! units, and mixing them up was a recurring bug (an indent in bytes used as
//! a cursor column, a hanging indent in bytes instead of columns):
//!
//! - **bytes**: plain `usize`, what `str` indexes with — syntax-tree spans,
//!   regex matches, [`LineInput`](crate::insert::line_input::LineInput)'s cursor;
//! - **chars**: [`CharCol`], the textarea's unit — its cursor column and the
//!   count `delete_str` takes; the editor's list, table and emphasis helpers;
//! - **display columns**: [`DisplayCol`], terminal cells as ratatui draws
//!   them — per grapheme cluster (`❤️`, `👨‍👩‍👧` and `🇩🇪` take two, `é` one),
//!   never per char: wrapping, hanging indents, carets and widths.
//!
//! The two typed units convert only through the functions here, and the
//! textarea is only reached through [`Cursor`] (`clippy.toml` disallows its
//! raw `cursor`/`Jump`/`delete_str`/`selection_range`), so passing one unit
//! where another is expected is a compile error.

use std::borrow::Cow;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Range, Sub, SubAssign};

use ratatui::buffer::CellWidth;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

mod textarea;
pub use textarea::Cursor;

#[cfg(test)]
mod tests;

/// Arithmetic within one unit (never across units).
macro_rules! unit {
    ($name:ident) => {
        impl $name {
            pub const ZERO: Self = Self(0);

            pub const fn new(n: usize) -> Self {
                Self(n)
            }

            pub const fn get(self) -> usize {
                self.0
            }

            pub const fn saturating_sub(self, rhs: Self) -> Self {
                Self(self.0.saturating_sub(rhs.0))
            }
        }

        impl Add for $name {
            type Output = Self;
            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl Sub for $name {
            type Output = Self;
            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl AddAssign for $name {
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }

        impl SubAssign for $name {
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }

        impl Sum for $name {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                Self(iter.map(Self::get).sum())
            }
        }
    };
}

/// Chars from the start of a line, or a number of chars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CharCol(usize);
unit!(CharCol);

impl CharCol {
    /// The chars in `s`: its length, and the column behind it.
    pub fn count(s: &str) -> Self {
        Self(s.chars().count())
    }

    /// The column of byte `at` of `line` (a char boundary).
    pub fn of_byte(line: &str, at: usize) -> Self {
        Self::count(&line[..at])
    }

    /// The byte offset of this column in `line`; the line end when past it.
    pub fn byte_in(self, line: &str) -> usize {
        line.char_indices()
            .nth(self.0)
            .map_or(line.len(), |(b, _)| b)
    }

    /// The leading whitespace of `line` (what `trim_start` strips).
    pub fn indent(line: &str) -> Self {
        Self(line.chars().take_while(|c| c.is_whitespace()).count())
    }
}

/// Terminal cells from the start of a line, or a width in cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisplayCol(usize);
unit!(DisplayCol);

impl DisplayCol {
    /// The width of `s` as ratatui draws it: the sum of its grapheme clusters.
    pub fn of(s: &str) -> Self {
        if s.is_ascii() {
            // One cluster per byte (`\r\n` is one, but a control char): fast path.
            return Self(s.bytes().filter(|b| !b.is_ascii_control()).count());
        }
        s.graphemes(true).map(Self::of_cluster).sum()
    }

    /// The cells ratatui's `Buffer` and `Span` give grapheme cluster `g`
    /// (`CellWidth`); a cluster holding a control char is not drawn at all.
    /// The vendored textarea measures with the same function
    /// (`util::cluster_width`).
    fn of_cluster(g: &str) -> Self {
        if g.contains(char::is_control) {
            Self::ZERO
        } else {
            Self(g.cell_width().into())
        }
    }

    /// The width of `line`'s leading whitespace.
    pub fn indent(line: &str) -> Self {
        Self::of(&line[..line.len() - line.trim_start().len()])
    }

    /// The byte length of the longest prefix of `text` at most `self` wide,
    /// in whole grapheme clusters (zero-width ones join the prefix).
    pub fn fitting_prefix(self, text: &str) -> usize {
        let mut used = Self::ZERO;
        text.grapheme_indices(true)
            .take_while(|&(_, g)| {
                used += Self::of_cluster(g);
                used <= self
            })
            .last()
            .map_or(0, |(i, g)| i + g.len())
    }

    /// For ratatui's `u16` coordinates; saturates instead of wrapping.
    pub fn to_u16(self) -> u16 {
        u16::try_from(self.0).unwrap_or(u16::MAX)
    }
}

/// `s` cut to at most `max` columns, ending in `…` when it was cut.
pub fn truncate(s: &str, max: DisplayCol) -> Cow<'_, str> {
    if DisplayCol::of(s) <= max {
        return Cow::Borrowed(s);
    }
    let Some(room) = max.get().checked_sub(1) else {
        return Cow::Borrowed("");
    };
    Cow::Owned(format!(
        "{}…",
        &s[..DisplayCol::new(room).fitting_prefix(s)]
    ))
}

/// The part of the one-line `text` that a field `width` columns wide shows,
/// scrolled so the caret at byte `cursor` stays in view with a column of its
/// own: the bytes shown and the caret's column among them.
pub fn caret_view(text: &str, cursor: usize, width: DisplayCol) -> (Range<usize>, DisplayCol) {
    if width == DisplayCol::ZERO {
        return (cursor..cursor, DisplayCol::ZERO);
    }
    let room = width - DisplayCol::new(1);
    let mut start = 0;
    while DisplayCol::of(&text[start..cursor]) > room {
        start = next_cluster(text, start);
    }
    let end = start + width.fitting_prefix(&text[start..]);
    (start..end.max(cursor), DisplayCol::of(&text[start..cursor]))
}

/// The grapheme cluster boundary after byte `at` of `text` (its end when
/// there is none): where a caret steps to, so it never splits a cluster.
pub fn next_cluster(text: &str, at: usize) -> usize {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    cursor
        .next_boundary(text, 0)
        .ok()
        .flatten()
        .unwrap_or(text.len())
}

/// The grapheme cluster boundary before byte `at` of `text`, if any.
pub fn prev_cluster(text: &str, at: usize) -> Option<usize> {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    cursor.prev_boundary(text, 0).ok().flatten()
}

impl From<u16> for DisplayCol {
    fn from(cells: u16) -> Self {
        Self(cells.into())
    }
}

/// A position in the editor's text: a row and the char column in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub row: usize,
    pub col: CharCol,
}

impl Pos {
    pub const fn new(row: usize, col: CharCol) -> Self {
        Self { row, col }
    }

    /// The start of `row`.
    pub const fn line_start(row: usize) -> Self {
        Self::new(row, CharCol::ZERO)
    }
}

/// `(row, char column)`, as `Card::description_cursor` stores it. One way
/// only: a bare pair says nothing about its unit.
impl From<Pos> for (usize, usize) {
    fn from(pos: Pos) -> Self {
        (pos.row, pos.col.get())
    }
}
