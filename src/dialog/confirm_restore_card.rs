//! Confirmation dialog before restoring an archived card.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::archived_cards::ArchivedCards;
use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect};
use crate::app::LoadedBoard;
use crate::model::card::Card;

/// Carries the Archived Cards listing it was opened from, to return to it.
pub struct ConfirmRestoreCard {
    pub card: Card,
    pub cards: Vec<Card>,
    pub selected: usize,
}

impl Dialog for ConfirmRestoreCard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore '{}'?", self.card.title);
        common::render_confirm(frame, area, "Restore Card", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => {
                let (cards, selected) = common::without_selected(&self.cards, self.selected);
                DialogOutcome::side_effect(DialogSideEffect::StageAndRestoreCard {
                    card: self.card.clone(),
                })
                .with_status(format!("Restored card '{}'", self.card.title))
                .with_follow(ArchivedCards::reopen_or_close(cards, selected))
            }
            Answer::No => ArchivedCards::reopen_or_close(self.cards.clone(), self.selected).into(),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Restore Card ", "restore card")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    #[test]
    fn n_and_esc_reopen_archived_cards_without_restoring() {
        let card = Card::new("Test".into());
        let cards = vec![card.clone()];
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let mut dialog = ConfirmRestoreCard {
                card: card.clone(),
                cards: cards.clone(),
                selected: 0,
            };
            let out = dialog.handle_key(key(code), None);
            assert!(out.side_effect.is_none());
            assert!(matches!(out.follow, super::super::Follow::Open(_)));
        }
    }

    #[test]
    fn y_applies_stage_and_restore_and_closes_when_empty() {
        let card = Card::new("Test".into());
        let cards = vec![card.clone()];
        let mut dialog = ConfirmRestoreCard {
            card: card.clone(),
            cards,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::StageAndRestoreCard { .. })
        ));
        assert!(matches!(out.follow, super::super::Follow::Close));
        assert_eq!(out.status, Some("Restored card 'Test'".into()));
    }

    #[test]
    fn y_reopens_archived_cards_when_more_cards_remain() {
        let card1 = Card::new("Test 1".into());
        let card2 = Card::new("Test 2".into());
        let cards = vec![card1.clone(), card2.clone()];
        let mut dialog = ConfirmRestoreCard {
            card: card1,
            cards,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.side_effect,
            Some(DialogSideEffect::StageAndRestoreCard { .. })
        ));
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
        assert_eq!(out.status, Some("Restored card 'Test 1'".into()));
    }

    #[test]
    fn help_and_unrelated_keys() {
        let card = Card::new("Test".into());
        let mut dialog = ConfirmRestoreCard {
            card: card.clone(),
            cards: vec![card],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, super::super::Follow::Help));
        let out = dialog.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
        assert!(dialog.help().is_some());
    }
}
