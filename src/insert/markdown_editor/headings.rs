//! Heading navigation (ADR-0039): `PgUp`/`PgDn` jump to the previous/next
//! heading (`Shift` selects), `Ctrl+O` opens the outline as a navigator
//! (`↑`/`↓` jump, `Enter`/`Esc` close, `t` pins it). Without headings,
//! `PgUp`/`PgDn` scroll a page as before. `F2` pins the outline too. The
//! outline is full screen only: in the popup, `Ctrl+O` and `F2` do nothing.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::MarkdownEditor;
use crate::command::Command;
use crate::insert::InsertOutcome;
use crate::insert::line_input::has_ctrl_or_cmd;
use crate::outline::{self, Heading, NO_HEADINGS, NavKey, Stop};
use crate::syntax::{self, Tree};
use crate::text_units::{CharCol, Cursor, Pos};

impl MarkdownEditor {
    /// The buffer's headings.
    pub fn headings(&self) -> Vec<Heading> {
        outline::headings(&Tree::from_lines(self.input.textarea.lines()))
    }

    /// A heading key's outcome, or `None` to handle the key as usual. Every
    /// other key closes the outline. `pinned`: the board's setting.
    pub(super) fn heading_key(
        &mut self,
        key: KeyEvent,
        pinned: Option<bool>,
    ) -> Option<InsertOutcome> {
        let ctrl = has_ctrl_or_cmd(key.modifiers);
        let select = key.modifiers.contains(KeyModifiers::SHIFT);
        let pin = || pinned.map(|on| InsertOutcome::Apply(Command::SetTocPinned { pinned: !on }));
        if self.focus && key.code == KeyCode::F(2) && key.modifiers.is_empty() {
            return pin();
        }
        if self.toc.navigating() {
            if self.focus && key.code == KeyCode::Char('t') && key.modifiers.is_empty() {
                // Stays open: pinning is seen while navigating.
                return pin();
            }
            match outline::nav_key(key, false) {
                Some(NavKey::Up) => return Some(self.jump(true, select)),
                Some(NavKey::Down) => return Some(self.jump(false, select)),
                Some(NavKey::Close) => {
                    self.toc.hide();
                    return Some(InsertOutcome::Stay);
                }
                None => {}
            }
        }
        self.toc.hide();
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);
        match key.code {
            // The outline is full screen only; the popup shows none.
            KeyCode::Char('o') if ctrl && self.focus => Some(if self.headings().is_empty() {
                InsertOutcome::StayWithStatus(Some(NO_HEADINGS.into()))
            } else {
                self.toc.navigate();
                InsertOutcome::Stay
            }),
            KeyCode::PageUp | KeyCode::PageDown if plain && !self.headings().is_empty() => {
                let outcome = self.jump(key.code == KeyCode::PageUp, select);
                self.toc.show(Instant::now());
                Some(outcome)
            }
            _ => None,
        }
    }

    /// Move the cursor to the previous (`up`) or next heading's text, or to
    /// the start/end of the text past the first/last; the heading goes to
    /// the top of the view. `select` extends the selection.
    fn jump(&mut self, up: bool, select: bool) -> InsertOutcome {
        let headings = self.headings();
        let rows: Vec<usize> = headings.iter().map(|h| h.row).collect();
        let ta = &mut self.input.textarea;
        let at = ta.pos().row;
        let stop = if up {
            outline::previous(&rows, at)
        } else {
            outline::next(&rows, at)
        };
        if select && !ta.is_selecting() {
            ta.start_selection();
        } else if !select {
            ta.cancel_selection();
        }
        let to = match stop {
            Stop::Heading(i) => {
                let row = headings[i].row;
                let line = &ta.lines()[row];
                let marker = syntax::line::heading(line).map_or(0, |(_, len)| len);
                self.scroll_to_cursor.set(true);
                Pos::new(row, CharCol::of_byte(line, marker))
            }
            Stop::Start => Pos::new(0, CharCol::ZERO),
            Stop::End => {
                let row = ta.lines().len() - 1;
                Pos::new(row, ta.line_end(row))
            }
        };
        ta.jump(to);
        InsertOutcome::Stay
    }
}
