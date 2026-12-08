//! Confirmation dialog before archiving the selected board from the
//! Board Selector. Uses the **Board Selector** as background layer.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogBackground, DialogHelp, DialogOutcome, DialogSideEffect};
use crate::app::{AppMode, LoadedBoard};

/// Carries the board name for the prompt, since the loaded board may
/// not be `Some` (the user is in Board Selector).
pub struct ConfirmArchiveBoard {
    pub board_name: String,
}

impl Dialog for ConfirmArchiveBoard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        common::render_confirm(
            frame,
            area,
            "Archive Board",
            &format!("Archive board '{}'?", self.board_name),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::side_effect(DialogSideEffect::ArchiveSelectedBoard)
                .with_close_to(AppMode::BoardSelector)
                .with_status(format!("Archived board '{}'", self.board_name)),
            Answer::No => DialogOutcome::close_to(AppMode::BoardSelector),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn background(&self) -> DialogBackground {
        DialogBackground::BoardSelector
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Archive Board ", "archive board")
    }
}
