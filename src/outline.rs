//! A description's outline: its headings, where heading navigation stops,
//! and the state of the table of contents that shows them (ADR-0039).
//!
//! Positions are plain row numbers — the editor's source rows or the focus
//! view's rendered rows — so both navigate with the same rules.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::syntax::{Kind, Tree};

/// How long the table of contents stays up after a heading jump.
pub const PEEK_TTL: Duration = Duration::from_secs(2);

/// The toast for `Ctrl+O` on a text without headings.
pub const NO_HEADINGS: &str = "No headings";

/// A document-level heading: its source row, level and text as the table of
/// contents shows it (inline markup and footnote references dropped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub row: usize,
    pub level: u8,
    pub title: String,
}

/// The headings of `tree`, in order. Only document-level ones: a heading in
/// a citation, a `>>>` quote or a footnote is part of that block's text.
pub fn headings(tree: &Tree) -> Vec<Heading> {
    (0..tree.row_count())
        .filter_map(|row| {
            let node = tree.row(row);
            let &Kind::Heading { level } = tree.kind(node) else {
                return None;
            };
            if tree.parent(node) != Some(tree.root()) {
                return None;
            }
            let title: String = tree
                .descendants(node)
                .filter(|&n| matches!(tree.kind(n), Kind::Plain))
                .filter(|&n| {
                    !tree
                        .ancestors(n)
                        .any(|a| matches!(tree.kind(a), Kind::FootnoteRef { .. }))
                })
                .map(|n| tree.str(n))
                .collect();
            Some(Heading {
                row,
                level,
                title: title.trim().to_string(),
            })
        })
        .collect()
}

/// The heading whose section holds `at`: the last one at or above it.
pub fn current(rows: &[usize], at: usize) -> Option<usize> {
    rows.partition_point(|&r| r <= at).checked_sub(1)
}

/// The headings `index` is nested in, nearest first: each one shallower than
/// the one before it.
pub fn ancestors(headings: &[Heading], index: usize) -> Vec<usize> {
    let mut level = headings[index].level;
    let mut out = Vec::new();
    for i in (0..index).rev() {
        if headings[i].level < level {
            level = headings[i].level;
            out.push(i);
        }
    }
    out
}

/// Where a heading jump lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Heading(usize),
    Start,
    End,
}

/// `PgDn`: the next heading below `at`, else the end of the document.
pub fn next(rows: &[usize], at: usize) -> Stop {
    match rows.iter().position(|&r| r > at) {
        Some(i) => Stop::Heading(i),
        None => Stop::End,
    }
}

/// `PgUp`: the start of the section `at` is in when below its heading, else
/// the heading before; above the first heading, the start of the document.
pub fn previous(rows: &[usize], at: usize) -> Stop {
    match current(rows, at) {
        Some(i) if rows[i] < at => Stop::Heading(i),
        Some(i) if i > 0 => Stop::Heading(i - 1),
        _ => Stop::Start,
    }
}

/// What a key does while the `Ctrl+O` navigator is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Up,
    Down,
    Close,
}

/// The navigator's keys: `↑`/`↓` and `PgUp`/`PgDn` (plain or with `Shift`)
/// jump, `Enter`, `Esc` and
/// `Ctrl+O` close. `letters` adds `k`/`j`, `[`/`]` and `o` (the focus view,
/// where letters type nothing). Any other key closes it and acts as usual.
pub fn nav_key(key: KeyEvent, letters: bool) -> Option<NavKey> {
    let ctrl = key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER);
    // Shift selects while jumping; other modifiers mean another key
    // (`Alt+↑` swaps table rows), which closes the navigator and acts.
    let arrow = (KeyModifiers::SHIFT | KeyModifiers::NONE).contains(key.modifiers);
    match key.code {
        KeyCode::Up | KeyCode::PageUp if arrow => Some(NavKey::Up),
        KeyCode::Down | KeyCode::PageDown if arrow => Some(NavKey::Down),
        KeyCode::Enter | KeyCode::Esc => Some(NavKey::Close),
        KeyCode::Char('o') if ctrl || letters => Some(NavKey::Close),
        KeyCode::Char('k' | '[') if letters && !ctrl => Some(NavKey::Up),
        KeyCode::Char('j' | ']') if letters && !ctrl => Some(NavKey::Down),
        _ => None,
    }
}

/// The table of contents' transient state: shown for a while after a jump,
/// or until closed while the `Ctrl+O` navigator is open. Its scroll offset
/// is kept by the renderer, so a tall list moves little between jumps.
#[derive(Debug, Default)]
pub struct TocPeek {
    until: Option<Instant>,
    navigating: bool,
    pub scroll: Cell<usize>,
}

impl TocPeek {
    /// After a heading jump: show it for [`PEEK_TTL`].
    pub fn show(&mut self, now: Instant) {
        self.until = Some(now + PEEK_TTL);
    }

    /// `Ctrl+O`: show it until closed.
    pub fn navigate(&mut self) {
        self.navigating = true;
    }

    pub fn hide(&mut self) {
        self.until = None;
        self.navigating = false;
    }

    pub fn navigating(&self) -> bool {
        self.navigating
    }

    #[cfg(test)]
    pub fn visible(&self) -> bool {
        self.navigating || self.until.is_some()
    }

    /// Whether the outline pops up over the text, where it is not pinned
    /// beside it: always while navigating; after a jump only when the board
    /// pins it (`pinned`) but there is no room — an unpinned outline stays
    /// out of the way.
    pub fn pops_up(&self, pinned: bool) -> bool {
        self.navigating || (pinned && self.until.is_some())
    }

    /// Hide it once its time is up (the navigator stays).
    pub fn tick(&mut self, now: Instant) {
        if self.until.is_some_and(|until| now >= until) {
            self.until = None;
        }
    }
}

/// First entry to show of `len` entries in `height` rows so that `current`
/// stays [`MARGIN`] entries off either edge, moving as little as possible
/// from `previous`.
pub fn scroll(previous: usize, current: Option<usize>, len: usize, height: usize) -> usize {
    const MARGIN: usize = 3;
    if len <= height || height == 0 {
        return 0;
    }
    let last = len - height;
    let mut top = previous.min(last);
    if let Some(cur) = current {
        let margin = MARGIN.min((height - 1) / 2);
        if cur < top + margin {
            top = cur.saturating_sub(margin);
        } else if cur + margin >= top + height {
            top = cur + margin + 1 - height;
        }
    }
    top.min(last)
}

#[cfg(test)]
mod tests;
