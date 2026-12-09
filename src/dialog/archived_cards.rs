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
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect, Follow, Listing};
use crate::app::LoadedBoard;
use crate::model::card::Card;

pub struct ArchivedCards {
    pub cards: Vec<Card>,
    pub selected: usize,
}

impl ArchivedCards {
    /// This listing of `cards` at row `selected` (clamped), unless it is empty.
    pub(crate) fn reopen_or_close(cards: Vec<Card>, selected: usize) -> Follow {
        if cards.is_empty() {
            Follow::Close
        } else {
            let selected = selected.min(cards.len() - 1);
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
                selected: self.selected,
            })),
            KeyCode::Char('x') if has_selection => {
                DialogOutcome::side_effect(DialogSideEffect::DeleteArchivedCard {
                    card_id: self.cards[self.selected].id.clone(),
                })
                .with_listing(Listing::ArchivedCards {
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

    /// The listing does not drop the row itself: it is re-read after the
    /// delete, which can fail.
    #[test]
    fn x_deletes_the_selected_card_and_relists() {
        let cards = vec![Card::new("One".into()), Card::new("Two".into())];
        let mut dialog = ArchivedCards {
            cards: cards.clone(),
            selected: 1,
        };
        let out = dialog.handle_key(key(KeyCode::Char('x')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::DeleteArchivedCard { ref card_id }) if *card_id == cards[1].id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedCards { selected: 1 })
        ));
        assert_eq!(dialog.cards.len(), 2);
    }

    #[test]
    fn reopening_closes_an_emptied_listing() {
        let Follow::Open(_) = ArchivedCards::reopen_or_close(vec![Card::new("A".into())], 5) else {
            panic!("expected the listing");
        };
        assert!(matches!(
            ArchivedCards::reopen_or_close(vec![], 0),
            Follow::Close
        ));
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
