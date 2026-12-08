//! Label Filter dialog — pick the label the board view is filtered by.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, common};
use crate::app::LoadedBoard;

pub struct LabelFilterPicker {
    pub selected_idx: usize,
}

impl Dialog for LabelFilterPicker {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, accent: Color) {
        let Some(board) = board else { return };
        common::render_label_marks(
            frame,
            area,
            " Filter by label ",
            accent,
            &board.meta.labels,
            self.selected_idx,
            |label| board.label_filter.as_ref() == Some(&label.id),
        );
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        let label_count = board.map_or(0, |b| b.meta.labels.len());
        match key.code {
            KeyCode::Char('?') => DialogOutcome::help(),
            KeyCode::Esc => DialogOutcome::close(),
            KeyCode::Down if self.selected_idx + 1 < label_count => {
                self.selected_idx += 1;
                DialogOutcome::stay()
            }
            KeyCode::Up if self.selected_idx > 0 => {
                self.selected_idx -= 1;
                DialogOutcome::stay()
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let Some(board) = board else {
                    return DialogOutcome::stay();
                };
                let Some(label) = board.meta.labels.get(self.selected_idx) else {
                    return DialogOutcome::stay();
                };
                // Picking the active label again clears the filter.
                let label_id =
                    (board.label_filter.as_ref() != Some(&label.id)).then(|| label.id.clone());
                DialogOutcome::side_effect(DialogSideEffect::SetLabelFilter { label_id })
                    .with_close()
            }
            _ => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Filter by label ",
            rows: vec![
                ("↑ / ↓", "select label"),
                (
                    "enter / space",
                    "show only cards with this label (again: clear)",
                ),
                ("esc", "back"),
            ],
        })
    }
}
