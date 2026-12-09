//! Archived Boards dialog — restore or hard-delete archived boards.
//! Renders over the **Board Selector** background.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::common::{self, row_marker};
use super::confirm_delete_board::ConfirmDeleteBoard;
use super::confirm_restore_board::ConfirmRestoreBoard;
use super::{Dialog, DialogBackground, DialogHelp, DialogOutcome, Follow};
use crate::app::{AppMode, LoadedBoard};
use crate::model::board::BoardMeta;

pub struct ArchivedBoards {
    pub boards: Vec<BoardMeta>,
    pub selected: usize,
}

impl ArchivedBoards {
    /// This listing of `boards` at row `selected` (clamped), unless it is
    /// empty — then back to the Board Selector it was opened from.
    pub(crate) fn reopen_or_close(boards: Vec<BoardMeta>, selected: usize) -> Follow {
        if boards.is_empty() {
            Follow::CloseTo(AppMode::BoardSelector)
        } else {
            let selected = selected.min(boards.len() - 1);
            Follow::Open(Box::new(Self { boards, selected }))
        }
    }
}

impl Dialog for ArchivedBoards {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let height = (self.boards.len() as u16 + 5)
            .min(area.height.saturating_sub(4))
            .max(6);
        let width = 54u16.min(area.width.saturating_sub(4));
        let block = Block::bordered()
            .title(" Archived Boards ")
            .border_style(Style::default().fg(Color::Yellow));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        if self.boards.is_empty() {
            common::render_empty(frame, inner, "No archived boards");
            return;
        }

        // Each board shows in its own accent color, not the open board's.
        let lines: Vec<Line> = self
            .boards
            .iter()
            .enumerate()
            .map(|(i, board)| {
                let selected = i == self.selected;
                let mut style = Style::default().fg(board.accent_color.to_ratatui_color());
                if selected {
                    style = style.add_modifier(Modifier::BOLD);
                }
                Line::from(Span::styled(
                    format!("{}{}", row_marker(selected), board.name),
                    style,
                ))
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        let has_selection = self.selected < self.boards.len();
        match key.code {
            KeyCode::Down if self.selected + 1 < self.boards.len() => {
                self.selected += 1;
                DialogOutcome::stay()
            }
            KeyCode::Up if self.selected > 0 => {
                self.selected -= 1;
                DialogOutcome::stay()
            }
            KeyCode::Enter if has_selection => DialogOutcome::open(Box::new(ConfirmRestoreBoard {
                board: self.boards[self.selected].clone(),
                selected: self.selected,
            })),
            KeyCode::Char('x') if has_selection => {
                DialogOutcome::open(Box::new(ConfirmDeleteBoard {
                    board: self.boards[self.selected].clone(),
                    selected: self.selected,
                }))
            }
            KeyCode::Char('?') => DialogOutcome::help(),
            KeyCode::Esc => DialogOutcome::close_to(AppMode::BoardSelector),
            _ => DialogOutcome::stay(),
        }
    }

    fn background(&self) -> DialogBackground {
        DialogBackground::BoardSelector
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Archived Boards ",
            rows: vec![
                ("↑ / ↓", "select board"),
                ("enter", "restore board"),
                ("x", "delete permanently"),
                ("esc", "close"),
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    #[test]
    fn enter_opens_confirm_restore_board() {
        let board = BoardMeta::new("My Archived Board".into());
        let mut dialog = ArchivedBoards {
            boards: vec![board.clone()],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
    }

    #[test]
    fn x_opens_confirm_delete_without_deleting() {
        let mut dialog = ArchivedBoards {
            boards: vec![BoardMeta::new("B".into())],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('x')), None);
        assert!(out.side_effect.is_none());
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
        assert_eq!(dialog.boards.len(), 1);
    }

    #[test]
    fn reopening_closes_an_emptied_listing_to_the_selector() {
        let Follow::Open(_) = ArchivedBoards::reopen_or_close(vec![BoardMeta::new("A".into())], 3)
        else {
            panic!("expected the listing");
        };
        assert!(matches!(
            ArchivedBoards::reopen_or_close(vec![], 0),
            Follow::CloseTo(AppMode::BoardSelector)
        ));
    }

    #[test]
    fn enter_on_empty_is_stay() {
        let mut dialog = ArchivedBoards {
            boards: vec![],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
    }

    #[test]
    fn navigation_and_esc() {
        let b1 = BoardMeta::new("Board 1".into());
        let b2 = BoardMeta::new("Board 2".into());
        let mut dialog = ArchivedBoards {
            boards: vec![b1, b2],
            selected: 0,
        };
        dialog.handle_key(key(KeyCode::Down), None);
        assert_eq!(dialog.selected, 1);
        dialog.handle_key(key(KeyCode::Down), None);
        assert_eq!(dialog.selected, 1);
        dialog.handle_key(key(KeyCode::Up), None);
        assert_eq!(dialog.selected, 0);

        let out = dialog.handle_key(key(KeyCode::Esc), None);
        assert!(matches!(
            out.follow,
            super::super::Follow::CloseTo(crate::app::AppMode::BoardSelector)
        ));
    }
}
