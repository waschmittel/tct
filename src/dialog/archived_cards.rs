//! Archived Cards dialog — lists archived cards for the current board
//! and lets the user restore or hard-delete them.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::common::{self, row_marker};
use super::confirm_restore_card::ConfirmRestoreCard;
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, Follow};
use crate::app::LoadedBoard;
use crate::model::card::Card;

pub struct ArchivedCards {
    pub cards: Vec<Card>,
    pub selected: usize,
}

impl ArchivedCards {
    /// Back to this listing after a confirmation, unless nothing is left in it.
    pub(super) fn reopen_or_close(cards: Vec<Card>, selected: usize) -> Follow {
        if cards.is_empty() {
            Follow::Close
        } else {
            Follow::Open(Box::new(Self { cards, selected }))
        }
    }
}

impl Dialog for ArchivedCards {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, accent: Color) {
        let height = (self.cards.len() as u16 + 4)
            .min(area.height.saturating_sub(4))
            .max(6);
        let width = 50u16.min(area.width.saturating_sub(4));
        let block = Block::bordered()
            .title(" Archived Cards ")
            .border_style(Style::default().fg(Color::Yellow));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        if self.cards.is_empty() {
            common::render_empty(frame, inner, "No archived cards");
            return;
        }

        let lines: Vec<Line> = self
            .cards
            .iter()
            .enumerate()
            .map(|(i, card)| {
                let selected = i == self.selected;
                let style = if selected {
                    common::selected_style(accent)
                } else {
                    Style::default()
                };
                let date = card.updated_at.format("%Y-%m-%d");
                let text = format!("{}{} ({date})", row_marker(selected), card.title);
                Line::from(Span::styled(text, style))
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        let has_selection = self.selected < self.cards.len();
        match key.code {
            KeyCode::Down if self.selected + 1 < self.cards.len() => {
                self.selected += 1;
                DialogOutcome::stay()
            }
            KeyCode::Up if self.selected > 0 => {
                self.selected -= 1;
                DialogOutcome::stay()
            }
            KeyCode::Enter if has_selection => DialogOutcome::open(Box::new(ConfirmRestoreCard {
                card: self.cards[self.selected].clone(),
                cards: self.cards.clone(),
                selected: self.selected,
            })),
            KeyCode::Char('x') if has_selection => {
                let card = self.cards.remove(self.selected);
                self.selected = self.selected.min(self.cards.len().saturating_sub(1));
                let out = DialogOutcome::side_effect(DialogSideEffect::DeleteArchivedCard {
                    card_id: card.id,
                    title: card.title,
                });
                if self.cards.is_empty() {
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
            title: " Help — Archived Cards ",
            rows: vec![
                ("↑ / ↓", "select card"),
                ("enter", "restore card"),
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
    fn enter_opens_confirm_restore_card() {
        let card = Card::new("My Archived Card".into());
        let mut dialog = ArchivedCards {
            cards: vec![card.clone()],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
    }

    #[test]
    fn enter_on_empty_is_stay() {
        let mut dialog = ArchivedCards {
            cards: vec![],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Enter), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
    }

    #[test]
    fn navigation_and_esc() {
        let c1 = Card::new("Card 1".into());
        let c2 = Card::new("Card 2".into());
        let mut dialog = ArchivedCards {
            cards: vec![c1, c2],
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
