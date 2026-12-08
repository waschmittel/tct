//! Label Picker dialog — toggle which labels are assigned to the
//! currently selected card.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::label_manager::LabelManager;
use super::{Dialog, DialogHelp, DialogOutcome, common};
use crate::app::LoadedBoard;
use crate::command::Command;

pub struct LabelPicker {
    pub selected_idx: usize,
}

impl LabelPicker {
    fn toggle_selected_label(&self, board: Option<&LoadedBoard>) -> DialogOutcome {
        let Some(board) = board else {
            return DialogOutcome::stay();
        };
        let (Some(label), Some(card_id)) = (
            board.meta.labels.get(self.selected_idx),
            board.current_card_id(),
        ) else {
            return DialogOutcome::stay();
        };
        DialogOutcome::apply(Command::ToggleLabel {
            card_id: card_id.clone(),
            label_id: label.id.clone(),
        })
    }
}

impl Dialog for LabelPicker {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, accent: Color) {
        let Some(board) = board else { return };
        let assigned = board
            .current_card()
            .map_or(&[][..], |c| c.label_ids.as_slice());
        common::render_label_marks(
            frame,
            area,
            " Labels ",
            accent,
            &board.meta.labels,
            self.selected_idx,
            |label| assigned.contains(&label.id),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        let label_count = board.map_or(0, |b| b.meta.labels.len());
        match key.code {
            // Works without labels too: the manager is where they are created.
            KeyCode::Char('L') => DialogOutcome::open(Box::new(LabelManager {
                selected_idx: 0,
                from_picker: true,
            })),
            KeyCode::Char('?') => DialogOutcome::help(),
            KeyCode::Esc => DialogOutcome::close(),
            _ if label_count == 0 => DialogOutcome::stay(),
            KeyCode::Down if self.selected_idx + 1 < label_count => {
                self.selected_idx += 1;
                DialogOutcome::stay()
            }
            KeyCode::Up if self.selected_idx > 0 => {
                self.selected_idx -= 1;
                DialogOutcome::stay()
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.toggle_selected_label(board),
            _ => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Labels ",
            rows: vec![
                ("↑ / ↓", "select label"),
                ("space / enter", "toggle label on card"),
                ("L", "manage labels (create, edit, delete)"),
                ("esc", "back"),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::Follow;
    use crossterm::event::{KeyEvent, KeyModifiers};

    #[test]
    fn uppercase_l_opens_label_manager_even_without_labels() {
        let mut picker = LabelPicker { selected_idx: 0 };
        let key = KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT);
        let outcome = picker.handle_key(key, None);
        assert!(matches!(outcome.follow, Follow::Open(_)));
    }
}
