//! Confirmation dialog before hard-deleting a label from the
//! Label Manager. On confirmation (or cancellation), reopens the
//! Label Manager dialog.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::label_manager::LabelManager;
use super::{Dialog, DialogHelp, DialogOutcome, Listing};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::label::Label;

pub struct ConfirmDeleteLabel {
    /// Index of the label in the board's label palette, used to look up
    /// the label at confirm time so the dialog stays in sync with any
    /// reorders happening underneath.
    pub label_idx: usize,
    /// Threaded through from the LabelManager so the reopened manager
    /// still returns to the LabelPicker on close.
    pub from_picker: bool,
}

impl ConfirmDeleteLabel {
    fn label<'a>(&self, board: Option<&'a LoadedBoard>) -> Option<&'a Label> {
        board.and_then(|b| b.meta.labels.get(self.label_idx))
    }

    fn manager(&self) -> Box<LabelManager> {
        Box::new(LabelManager {
            selected_idx: self.label_idx,
            from_picker: self.from_picker,
        })
    }
}

impl Dialog for ConfirmDeleteLabel {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let name = self.label(board).map_or("this label", |l| l.name.as_str());
        common::render_confirm(
            frame,
            area,
            "Delete Label",
            &format!("Delete '{name}' from all cards?"),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => match self.label(board) {
                Some(label) => DialogOutcome::apply(Command::DeleteLabel {
                    label_id: label.id.clone(),
                })
                .with_listing(Listing::Labels {
                    select: vec![label.id.clone()],
                    row: self.label_idx,
                    from_picker: self.from_picker,
                }),
                None => DialogOutcome::open(self.manager()),
            },
            Answer::No => DialogOutcome::open(self.manager()),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Delete Label ", "delete label from all cards")
    }
}
