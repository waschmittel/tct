//! Confirmation dialog before restoring an archived board from the
//! Board Selector. Uses the **Board Selector** as background layer.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogBackground, DialogHelp, DialogOutcome, DialogSideEffect, Listing};
use crate::app::LoadedBoard;
use crate::model::board::BoardMeta;

/// Returns to the Archived Boards listing it was opened from, at its row.
pub struct ConfirmRestoreBoard {
    pub board: BoardMeta,
    pub selected: usize,
}

impl ConfirmRestoreBoard {
    fn listing(&self) -> Listing {
        Listing::ArchivedBoards {
            selected: self.selected,
        }
    }
}

impl Dialog for ConfirmRestoreBoard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore board '{}'?", self.board.name);
        common::render_confirm(frame, area, "Restore Board", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::side_effect(DialogSideEffect::RestoreArchivedBoard {
                board_id: self.board.id.clone(),
            })
            .with_listing(self.listing()),
            Answer::No => DialogOutcome::listing(self.listing()),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn background(&self) -> DialogBackground {
        DialogBackground::BoardSelector
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Restore Board ", "restore board")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::Follow;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    fn dialog(selected: usize) -> ConfirmRestoreBoard {
        ConfirmRestoreBoard {
            board: BoardMeta::new("Board A".into()),
            selected,
        }
    }

    #[test]
    fn n_and_esc_return_to_the_listing_without_restoring() {
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let out = dialog(1).handle_key(key(code), None);
            assert!(out.side_effect.is_none());
            assert!(matches!(
                out.follow,
                Follow::Listing(Listing::ArchivedBoards { selected: 1 })
            ));
        }
    }

    /// The listing is re-read after the restore: the dialog does not guess
    /// whether the board is gone from it.
    #[test]
    fn y_restores_and_returns_to_the_listing_at_its_row() {
        let mut d = dialog(1);
        let out = d.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::RestoreArchivedBoard { ref board_id }) if *board_id == d.board.id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedBoards { selected: 1 })
        ));
    }

    #[test]
    fn background_is_board_selector() {
        assert_eq!(dialog(0).background(), DialogBackground::BoardSelector);
    }

    #[test]
    fn help_and_unrelated_keys() {
        let mut d = dialog(0);
        let out = d.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, Follow::Help));
        let out = d.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, Follow::Stay));
        assert!(d.help().is_some());
    }
}
