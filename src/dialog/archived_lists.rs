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
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, Follow, Listing};
use crate::app::LoadedBoard;
use crate::model::list::CardList;
use crate::plural::count;

pub struct ArchivedLists {
    pub lists: Vec<CardList>,
    pub selected: usize,
}

impl ArchivedLists {
    /// This listing of `lists` at row `selected` (clamped), unless it is empty.
    pub(crate) fn reopen_or_close(lists: Vec<CardList>, selected: usize) -> Follow {
        if lists.is_empty() {
            Follow::Close
        } else {
            let selected = selected.min(lists.len() - 1);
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
                    "{}{} ({})",
                    row_marker(selected),
                    list.name,
                    count(list.card_ids.len(), "card")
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
                selected: self.selected,
            })),
            KeyCode::Char('x') if has_selection => {
                DialogOutcome::side_effect(DialogSideEffect::DeleteArchivedList {
                    list_id: self.lists[self.selected].id.clone(),
                })
                .with_listing(Listing::ArchivedLists {
                    selected: self.selected,
                })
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

    /// The listing does not drop the row itself: it is re-read after the
    /// delete, which can fail.
    #[test]
    fn x_deletes_the_selected_list_and_relists() {
        let lists = vec![CardList::new("One".into()), CardList::new("Two".into())];
        let mut dialog = ArchivedLists {
            lists: lists.clone(),
            selected: 1,
        };
        let out = dialog.handle_key(key(KeyCode::Char('x')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::DeleteArchivedList { ref list_id }) if *list_id == lists[1].id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedLists { selected: 1 })
        ));
        assert_eq!(dialog.lists.len(), 2);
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
