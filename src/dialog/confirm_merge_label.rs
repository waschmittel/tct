//! Confirmation dialog before renaming a label onto another label's name,
//! which merges the two. Reopens the Label Manager either way.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::label_manager::LabelManager;
use super::{Dialog, DialogHelp, DialogOutcome, Listing};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::id::LabelId;

pub struct ConfirmMergeLabel {
    pub label_id: LabelId,
    /// Index of the renamed label in the manager, restored on cancel.
    pub label_idx: usize,
    /// The name it was renamed to, i.e. the surviving label's.
    pub name: String,
    pub from_picker: bool,
}

impl ConfirmMergeLabel {
    fn manager(&self, selected_idx: usize) -> Box<LabelManager> {
        Box::new(LabelManager {
            selected_idx,
            from_picker: self.from_picker,
        })
    }

    /// The label that already has the new name, which the renamed one merges into.
    fn survivor(&self, board: Option<&LoadedBoard>) -> Option<LabelId> {
        board?
            .meta
            .labels
            .iter()
            .find(|l| l.id != self.label_id && l.name == self.name)
            .map(|l| l.id.clone())
    }
}

impl Dialog for ConfirmMergeLabel {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let old = board
            .and_then(|b| b.meta.labels.iter().find(|l| l.id == self.label_id))
            .map_or("this label", |l| l.name.as_str());
        common::render_confirm(
            frame,
            area,
            "Merge Labels",
            &format!("Merge '{old}' into '{}'?", self.name),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::apply(Command::RenameLabel {
                label_id: self.label_id.clone(),
                name: self.name.clone(),
            })
            .with_listing(Listing::Labels {
                // The renamed label while it exists (the merge failed).
                select: [Some(self.label_id.clone()), self.survivor(board)]
                    .into_iter()
                    .flatten()
                    .collect(),
                row: self.label_idx,
                from_picker: self.from_picker,
            }),
            Answer::No => DialogOutcome::open(self.manager(self.label_idx)),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Merge Labels ", "merge the labels")
    }
}
