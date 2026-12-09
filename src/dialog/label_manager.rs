//! Label Manager dialog — create, rename, recolor, reorder, or delete
//! labels in the board's label palette.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::color_picker::ColorPicker;
use super::confirm_delete_label::ConfirmDeleteLabel;
use super::label_picker::LabelPicker;
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, Listing, common};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::id::LabelId;
use crate::model::label::Label;

pub struct LabelManager {
    pub selected_idx: usize,
    /// Opened from the LabelPicker — closing returns to the picker
    /// instead of leaving Dialog mode.
    pub from_picker: bool,
}

impl LabelManager {
    /// Moves the selected label to `to` in the palette; the selection
    /// follows the label, wherever the move left it.
    fn move_selected_label(&self, label: &Label, to: usize) -> DialogOutcome {
        DialogOutcome::apply(Command::ReorderLabels {
            from: self.selected_idx,
            to,
        })
        .with_listing(Listing::Labels {
            select: vec![label.id.clone()],
            row: self.selected_idx,
            from_picker: self.from_picker,
        })
    }

    /// The manager on the first label of `select` in `labels`, else on row
    /// `row` (clamped).
    pub(crate) fn selecting(
        labels: &[Label],
        select: &[LabelId],
        row: usize,
        from_picker: bool,
    ) -> Self {
        let selected_idx = select
            .iter()
            .find_map(|id| labels.iter().position(|l| l.id == *id))
            .unwrap_or_else(|| row.min(labels.len().saturating_sub(1)));
        Self {
            selected_idx,
            from_picker,
        }
    }
}

impl Dialog for LabelManager {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, _accent: Color) {
        let Some(board) = board else { return };

        let labels = &board.meta.labels;
        let height = (labels.len() as u16 + 6)
            .min(area.height.saturating_sub(4))
            .max(8);
        let width = 40u16.min(area.width.saturating_sub(4));
        let block = Block::bordered()
            .title(" Label Manager ")
            .border_style(Style::default().fg(Color::Yellow));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        if labels.is_empty() {
            common::render_empty(frame, inner, "No labels.");
            return;
        }

        // Each label is a chip filled with its color; the unselected row
        // prefix must stay unfilled, so it is a span of its own.
        let lines: Vec<Line> = labels
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let chip = format!(" {} ", label.name);
                let chip_style = Style::default()
                    .fg(Color::Black)
                    .bg(label.color.to_ratatui_color());
                if i == self.selected_idx {
                    common::marked_row(chip, chip_style, true)
                } else {
                    Line::from(vec![
                        Span::raw(common::row_marker(false)),
                        Span::styled(chip, chip_style),
                    ])
                }
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        let label_count = board.map_or(0, |b| b.meta.labels.len());
        let selected_label = board.and_then(|b| b.meta.labels.get(self.selected_idx));
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        match (key.code, shift) {
            (KeyCode::Down, false) if self.selected_idx + 1 < label_count => {
                self.selected_idx += 1;
                DialogOutcome::stay()
            }
            (KeyCode::Up, false) if self.selected_idx > 0 => {
                self.selected_idx -= 1;
                DialogOutcome::stay()
            }
            (KeyCode::Down, true) if self.selected_idx + 1 < label_count => match selected_label {
                Some(label) => self.move_selected_label(label, self.selected_idx + 1),
                None => DialogOutcome::stay(),
            },
            (KeyCode::Up, true) if self.selected_idx > 0 => match selected_label {
                Some(label) => self.move_selected_label(label, self.selected_idx - 1),
                None => DialogOutcome::stay(),
            },
            (KeyCode::Char('n'), _) => {
                DialogOutcome::side_effect(DialogSideEffect::StartNewLabelInsert {
                    from_picker: self.from_picker,
                })
            }
            (KeyCode::Char('e'), _) => match selected_label {
                Some(label) => {
                    DialogOutcome::side_effect(DialogSideEffect::StartRenameLabelInsert {
                        label_idx: self.selected_idx,
                        current_name: label.name.clone(),
                        from_picker: self.from_picker,
                    })
                }
                None => DialogOutcome::stay(),
            },
            (KeyCode::Char('c'), _) => match selected_label {
                Some(label) => DialogOutcome::apply(Command::SetLabelColor {
                    label_id: label.id.clone(),
                    color: label.color.next(),
                }),
                None => DialogOutcome::stay(),
            },
            (KeyCode::Char('C'), _) => match selected_label {
                Some(label) => DialogOutcome::open(Box::new(ColorPicker::for_label(
                    label.color,
                    label.id.clone(),
                    self.selected_idx,
                    self.from_picker,
                ))),
                None => DialogOutcome::stay(),
            },
            (KeyCode::Char('d'), _) if label_count > 0 => {
                DialogOutcome::open(Box::new(ConfirmDeleteLabel {
                    label_idx: self.selected_idx,
                    from_picker: self.from_picker,
                }))
            }
            (KeyCode::Char('?'), _) => DialogOutcome::help(),
            (KeyCode::Esc, _) if self.from_picker => {
                DialogOutcome::open(Box::new(LabelPicker { selected_idx: 0 }))
            }
            (KeyCode::Esc, _) => DialogOutcome::close(),
            _ => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Label Manager ",
            rows: vec![
                ("↑ / ↓", "select label"),
                ("shift+↑/↓", "reorder label"),
                ("n", "new label"),
                ("e", "rename label"),
                ("c", "cycle preset color"),
                ("C", "pick color"),
                ("d", "delete label"),
                ("esc", "close"),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialog::Follow;
    use crate::model::board::BoardMeta;
    use crate::model::label::{Label, LabelColor};
    use std::collections::HashMap;

    fn board_with_label() -> LoadedBoard {
        let mut meta = BoardMeta::new("Test".into());
        meta.labels.push(Label::new("bug".into(), LabelColor::Red));
        LoadedBoard::new(meta, vec![], HashMap::new())
    }

    fn press(mgr: &mut LabelManager, code: KeyCode, board: Option<&LoadedBoard>) -> DialogOutcome {
        mgr.handle_key(KeyEvent::new(code, KeyModifiers::empty()), board)
    }

    #[test]
    fn selecting_prefers_the_first_label_still_there_else_the_clamped_row() {
        let labels = vec![
            Label::new("bug".into(), LabelColor::Red),
            Label::new("defect".into(), LabelColor::Green),
        ];
        let gone = Label::new("gone".into(), LabelColor::Blue).id;
        let pick = |select: &[LabelId], row| LabelManager::selecting(&labels, select, row, true);
        let both = [gone.clone(), labels[1].id.clone(), labels[0].id.clone()];
        assert_eq!(pick(&both, 0).selected_idx, 1);
        assert_eq!(pick(&[gone], 5).selected_idx, 1, "clamped to the last row");
        assert!(pick(&[], 0).from_picker);
        assert_eq!(
            LabelManager::selecting(&[], &[], 3, false).selected_idx,
            0,
            "no labels"
        );
    }

    #[test]
    fn esc_from_picker_reopens_picker() {
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: true,
        };
        let outcome = press(&mut mgr, KeyCode::Esc, None);
        assert!(matches!(outcome.follow, Follow::Open(_)));
    }

    #[test]
    fn esc_without_picker_origin_closes_and_restores_origin_mode() {
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: false,
        };
        let outcome = press(&mut mgr, KeyCode::Esc, None);
        assert!(matches!(outcome.follow, Follow::Close));
    }

    #[test]
    fn d_opens_delete_confirmation() {
        let board = board_with_label();
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: false,
        };
        let outcome = press(&mut mgr, KeyCode::Char('d'), Some(&board));
        assert!(matches!(outcome.follow, Follow::Open(_)));
    }

    #[test]
    fn x_is_not_bound() {
        let board = board_with_label();
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: false,
        };
        let outcome = press(&mut mgr, KeyCode::Char('x'), Some(&board));
        assert!(matches!(outcome.follow, Follow::Stay));
    }

    #[test]
    fn question_mark_shows_dialog_help() {
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: false,
        };
        let outcome = press(&mut mgr, KeyCode::Char('?'), None);
        assert!(matches!(outcome.follow, Follow::Help));
        assert!(mgr.help().is_some());
    }

    #[test]
    fn capital_c_opens_color_picker_for_selected_label() {
        let board = board_with_label();
        let mut mgr = LabelManager {
            selected_idx: 0,
            from_picker: false,
        };
        let outcome = press(&mut mgr, KeyCode::Char('C'), Some(&board));
        assert!(matches!(outcome.follow, Follow::Open(_)));
    }
}
