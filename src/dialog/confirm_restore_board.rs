//! Confirmation dialog before restoring an archived board from the
//! Board Selector. Uses the **Board Selector** as background layer.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::archived_boards::ArchivedBoards;
use super::common::{self, Answer};
use super::{Dialog, DialogBackground, DialogHelp, DialogOutcome, DialogSideEffect};
use crate::app::LoadedBoard;
use crate::model::board::BoardMeta;

/// Carries the Archived Boards listing it was opened from, to return to it.
pub struct ConfirmRestoreBoard {
    pub board: BoardMeta,
    pub boards: Vec<BoardMeta>,
    pub selected: usize,
}

impl Dialog for ConfirmRestoreBoard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore board '{}'?", self.board.name);
        common::render_confirm(frame, area, "Restore Board", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => {
                let (boards, selected) = common::without_selected(&self.boards, self.selected);
                DialogOutcome::side_effect(DialogSideEffect::RestoreArchivedBoard {
                    board_id: self.board.id.clone(),
                })
                .with_status(format!("Restored board '{}'", self.board.name))
                .with_follow(ArchivedBoards::reopen_or_close(boards, selected))
            }
            Answer::No => {
                ArchivedBoards::reopen_or_close(self.boards.clone(), self.selected).into()
            }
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
    use crossterm::event::{KeyCode, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    #[test]
    fn n_and_esc_reopen_archived_boards_without_restoring() {
        let board = BoardMeta::new("Board A".into());
        let boards = vec![board.clone()];
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let mut dialog = ConfirmRestoreBoard {
                board: board.clone(),
                boards: boards.clone(),
                selected: 0,
            };
            let out = dialog.handle_key(key(code), None);
            assert!(out.side_effect.is_none());
            assert!(matches!(out.follow, super::super::Follow::Open(_)));
        }
    }

    #[test]
    fn y_applies_restore_side_effect_and_closes_to_board_selector_when_empty() {
        let board = BoardMeta::new("Board A".into());
        let boards = vec![board.clone()];
        let mut dialog = ConfirmRestoreBoard {
            board: board.clone(),
            boards,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::RestoreArchivedBoard { .. })
        ));
        assert!(matches!(
            out.follow,
            super::super::Follow::CloseTo(crate::app::AppMode::BoardSelector)
        ));
        assert_eq!(out.status, Some("Restored board 'Board A'".into()));
    }

    #[test]
    fn y_reopens_archived_boards_when_more_boards_remain() {
        let b1 = BoardMeta::new("Board 1".into());
        let b2 = BoardMeta::new("Board 2".into());
        let boards = vec![b1.clone(), b2.clone()];
        let mut dialog = ConfirmRestoreBoard {
            board: b1,
            boards,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::RestoreArchivedBoard { .. })
        ));
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
        assert_eq!(out.status, Some("Restored board 'Board 1'".into()));
    }

    #[test]
    fn background_is_board_selector() {
        let board = BoardMeta::new("Board A".into());
        let dialog = ConfirmRestoreBoard {
            board: board.clone(),
            boards: vec![board],
            selected: 0,
        };
        assert_eq!(dialog.background(), DialogBackground::BoardSelector);
    }

    #[test]
    fn help_and_unrelated_keys() {
        let board = BoardMeta::new("Board A".into());
        let mut dialog = ConfirmRestoreBoard {
            board: board.clone(),
            boards: vec![board],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, super::super::Follow::Help));
        let out = dialog.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
        assert!(dialog.help().is_some());
    }
}
