//! Confirmation dialog before archiving the selected card.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome};
use crate::app::LoadedBoard;
use crate::command::Command;

/// Holds no payload — resolves the current card id from the loaded board
/// at confirm time so the command operates on whatever is selected when
/// the user presses **y**.
pub struct ConfirmArchiveCard;

impl Dialog for ConfirmArchiveCard {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let name = board
            .and_then(|b| b.current_card())
            .map_or("this card", |c| c.title.as_str());
        common::render_confirm(frame, area, "Archive Card", &format!("Archive '{name}'?"));
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => match board.and_then(|b| b.current_card()) {
                Some(card) => DialogOutcome::apply_and_close(Command::ArchiveCard {
                    card_id: card.id.clone(),
                })
                .with_status(format!("Archived card '{}'", card.title)),
                None => DialogOutcome::close(),
            },
            Answer::No => DialogOutcome::close(),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Archive Card ", "archive card")
    }
}
