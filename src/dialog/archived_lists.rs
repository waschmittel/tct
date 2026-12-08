//! Archived Lists dialog — restore or hard-delete archived lists for
//! the current board.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::common::{self, row_marker};
use super::confirm_restore_list::ConfirmRestoreList;
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, Follow};
use crate::app::LoadedBoard;
use crate::model::list::CardList;

pub struct ArchivedLists {
    pub lists: Vec<CardList>,
    pub selected: usize,
}

impl ArchivedLists {
    /// Back to this listing after a confirmation, unless nothing is left in it.
    pub(super) fn reopen_or_close(lists: Vec<CardList>, selected: usize) -> Follow {
        if lists.is_empty() {
            Follow::Close
        } else {
            Follow::Open(Box::new(Self { lists, selected }))
        }
    }
}

impl Dialog for ArchivedLists {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, accent: Color) {
        let height = (self.lists.len() as u16 + 5)
            .min(area.height.saturating_sub(4))
            .max(6);
        let width = 54u16.min(area.width.saturating_sub(4));
        let block = Block::bordered()
            .title(" Archived Lists ")
            .border_style(Style::default().fg(Color::Yellow));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        if self.lists.is_empty() {
            common::render_empty(frame, inner, "No archived lists");
            return;
        }

        let lines: Vec<Line> = self
            .lists
            .iter()
            .enumerate()
            .map(|(i, list)| {
                let selected = i == self.selected;
                let style = if selected {
                    common::selected_style(accent)
                } else {
                    Style::default()
                };
                let text = format!(
                    "{}{} ({} cards)",
                    row_marker(selected),
                    list.name,
                    list.card_ids.len()
                );
                Line::from(Span::styled(text, style))
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        let has_selection = self.selected < self.lists.len();
        match key.code {
            KeyCode::Down if self.selected + 1 < self.lists.len() => {
                self.selected += 1;
                DialogOutcome::stay()
            }
            KeyCode::Up if self.selected > 0 => {
                self.selected -= 1;
                DialogOutcome::stay()
            }
            KeyCode::Enter if has_selection => DialogOutcome::open(Box::new(ConfirmRestoreList {
                list: self.lists[self.selected].clone(),
                lists: self.lists.clone(),
                selected: self.selected,
            })),
            KeyCode::Char('x') if has_selection => {
                let list = self.lists.remove(self.selected);
                self.selected = self.selected.min(self.lists.len().saturating_sub(1));
                let out = DialogOutcome::side_effect(DialogSideEffect::DeleteArchivedList {
                    list_id: list.id,
                    name: list.name,
                    card_ids: list.card_ids,
                });
                if self.lists.is_empty() {
                    out.with_close()
                } else {
                    out
                }
            }
            KeyCode::Char('?') => DialogOutcome::help(),
            KeyCode::Esc => DialogOutcome::close(),
            _ => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Archived Lists ",
            rows: vec![
                ("↑ / ↓", "select list"),
                ("enter", "restore list"),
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
    fn enter_opens_confirm_restore_list() {
        let list = CardList::new("My Archived List".into());
        let mut dialog = ArchivedLists {
            lists: vec![list.clone()],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
    }

    #[test]
    fn enter_on_empty_is_stay() {
        let mut dialog = ArchivedLists {
            lists: vec![],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
    }

    #[test]
    fn navigation_and_esc() {
        let l1 = CardList::new("List 1".into());
        let l2 = CardList::new("List 2".into());
        let mut dialog = ArchivedLists {
            lists: vec![l1, l2],
            selected: 0,
        };
        dialog.handle_key(key(KeyCode::Down), None);
        assert_eq!(dialog.selected, 1);
        dialog.handle_key(key(KeyCode::Down), None);
        assert_eq!(dialog.selected, 1);
        dialog.handle_key(key(KeyCode::Up), None);
        assert_eq!(dialog.selected, 0);

        let out = dialog.handle_key(key(KeyCode::Esc), None);
        assert!(matches!(out.follow, super::super::Follow::Close));
    }
}
