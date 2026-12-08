//! Confirmation dialog before clearing the selected card's due date.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome};
use crate::app::LoadedBoard;
use crate::command::Command;

/// Holds no payload — resolves the current card id from the loaded board
/// at confirm time, like [`super::confirm_archive_card::ConfirmArchiveCard`].
pub struct ConfirmClearDueDate;

impl Dialog for ConfirmClearDueDate {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let name = board
            .and_then(|b| b.current_card())
            .map_or("this card", |c| c.title.as_str());
        common::render_confirm(
            frame,
            area,
            "Clear Due Date",
            &format!("Clear due date of '{name}'?"),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => match board.and_then(|b| b.current_card()) {
                Some(card) => DialogOutcome::apply_and_close(Command::ClearDueDate {
                    card_id: card.id.clone(),
                })
                .with_status(format!("Cleared due date of '{}'", card.title)),
                None => DialogOutcome::close(),
            },
            Answer::No => DialogOutcome::close(),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Clear Due Date ", "clear due date")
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
    fn n_and_esc_close_without_applying() {
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let out = ConfirmClearDueDate.handle_key(key(code), None);
            assert!(out.apply.is_none());
            assert!(matches!(out.follow, super::super::Follow::Close));
        }
    }

    #[test]
    fn y_without_a_card_just_closes() {
        let out = ConfirmClearDueDate.handle_key(key(KeyCode::Char('y')), None);
        assert!(out.apply.is_none());
        assert!(matches!(out.follow, super::super::Follow::Close));
    }

    #[test]
    fn help_and_unrelated_keys() {
        let out = ConfirmClearDueDate.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, super::super::Follow::Help));
        let out = ConfirmClearDueDate.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
        assert!(ConfirmClearDueDate.help().is_some());
    }
}
