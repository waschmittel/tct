//! Confirmation dialog before archiving the selected list.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::list::CardList;

/// Holds no payload — resolves the selected list from the loaded board at
/// confirm time, like [`super::confirm_archive_card::ConfirmArchiveCard`].
pub struct ConfirmArchiveList;

fn selected_list(board: Option<&LoadedBoard>) -> Option<&CardList> {
    board.and_then(|b| b.lists.get(b.selected_list))
}

impl Dialog for ConfirmArchiveList {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let name = selected_list(board).map_or("this list", |l| l.name.as_str());
        common::render_confirm(
            frame,
            area,
            "Archive List",
            &format!("Archive list '{name}'?"),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => match selected_list(board) {
                Some(list) => DialogOutcome::apply_and_close(Command::ArchiveList {
                    list_id: list.id.clone(),
                })
                .with_status(format!("Archived list '{}'", list.name)),
                None => DialogOutcome::close(),
            },
            Answer::No => DialogOutcome::close(),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Archive List ", "archive list")
    }
}
