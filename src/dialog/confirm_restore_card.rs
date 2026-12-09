//! Confirmation dialog before restoring an archived card.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome, Listing};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::card::Card;

/// Returns to the Archived Cards listing it was opened from, at its row.
pub struct ConfirmRestoreCard {
    pub card: Card,
    pub selected: usize,
}

impl ConfirmRestoreCard {
    fn listing(&self) -> Listing {
        Listing::ArchivedCards {
            selected: self.selected,
        }
    }
}

impl Dialog for ConfirmRestoreCard {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore '{}'?", self.card.title);
        common::render_confirm(frame, area, "Restore Card", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::apply(Command::RestoreCard {
                card_id: self.card.id.clone(),
            })
            .with_listing(self.listing()),
            Answer::No => DialogOutcome::listing(self.listing()),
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
    use crate::dialog::Follow;
    use crossterm::event::{KeyCode, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    fn dialog(selected: usize) -> ConfirmRestoreCard {
        ConfirmRestoreCard {
            card: Card::new("Test".into()),
            selected,
        }
    }

    #[test]
    fn n_and_esc_return_to_the_listing_without_restoring() {
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let out = dialog(1).handle_key(key(code), None);
            assert!(out.apply.is_none());
            assert!(matches!(
                out.follow,
                Follow::Listing(Listing::ArchivedCards { selected: 1 })
            ));
        }
    }

    /// A plain `RestoreCard`: the archived card is on the loaded board
    /// already, nothing is staged into memory before the command runs.
    #[test]
    fn y_restores_and_returns_to_the_listing_at_its_row() {
        let mut d = dialog(1);
        let out = d.handle_key(key(KeyCode::Char('y')), None);
        assert!(out.side_effect.is_none());
        assert!(matches!(
            out.apply,
            Some(Command::RestoreCard { ref card_id }) if *card_id == d.card.id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedCards { selected: 1 })
        ));
    }

    #[test]
    fn help_and_unrelated_keys() {
        let mut d = dialog(0);
        let out = d.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, Follow::Help));
        let out = d.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, Follow::Stay));
        assert!(d.help().is_some());
    }
}
