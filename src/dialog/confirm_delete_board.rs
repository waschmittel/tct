//! Confirmation dialog before permanently deleting an archived board
//! (more impactful than deleting a card: the board's cards go with it).
//! Uses the **Board Selector** as background layer.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogBackground, DialogHelp, DialogOutcome, DialogSideEffect, Listing};
use crate::app::LoadedBoard;
use crate::model::board::BoardMeta;

/// Returns to the Archived Boards listing it was opened from, at its row.
pub struct ConfirmDeleteBoard {
    pub board: BoardMeta,
    pub selected: usize,
}

impl ConfirmDeleteBoard {
    fn listing(&self) -> Listing {
        Listing::ArchivedBoards {
            selected: self.selected,
        }
    }
}

impl Dialog for ConfirmDeleteBoard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Permanently delete board '{}'?", self.board.name);
        common::render_confirm(frame, area, "Delete Board", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::side_effect(DialogSideEffect::DeleteArchivedBoard {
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
        common::confirm_help(" Help — Delete Board ", "delete permanently")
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

    fn dialog(selected: usize) -> ConfirmDeleteBoard {
        ConfirmDeleteBoard {
            board: BoardMeta::new("Board 0".into()),
            selected,
        }
    }

    #[test]
    fn n_and_esc_return_to_the_listing_without_deleting() {
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let out = dialog(1).handle_key(key(code), None);
            assert!(out.side_effect.is_none());
            assert!(matches!(
                out.follow,
                Follow::Listing(Listing::ArchivedBoards { selected: 1 })
            ));
        }
    }

    /// The listing is re-read after the delete, which can fail.
    #[test]
    fn y_deletes_and_returns_to_the_listing_at_its_row() {
        let mut d = dialog(2);
        let out = d.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::DeleteArchivedBoard { ref board_id }) if *board_id == d.board.id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedBoards { selected: 2 })
        ));
    }

    #[test]
    fn help_and_unrelated_keys() {
        let mut d = dialog(0);
        assert!(matches!(
            d.handle_key(key(KeyCode::Char('?')), None).follow,
            Follow::Help
        ));
        assert!(matches!(
            d.handle_key(key(KeyCode::Char('z')), None).follow,
            Follow::Stay
        ));
        assert!(d.help().is_some());
        assert_eq!(d.background(), DialogBackground::BoardSelector);
    }
}
