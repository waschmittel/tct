//! Confirmation dialog before restoring an archived list.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome, Listing};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::list::CardList;

/// Returns to the Archived Lists listing it was opened from, at its row.
pub struct ConfirmRestoreList {
    pub list: CardList,
    pub selected: usize,
}

impl ConfirmRestoreList {
    fn listing(&self) -> Listing {
        Listing::ArchivedLists {
            selected: self.selected,
        }
    }
}

impl Dialog for ConfirmRestoreList {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore list '{}'?", self.list.name);
        common::render_confirm(frame, area, "Restore List", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::apply(Command::RestoreList {
                list_id: self.list.id.clone(),
            })
            .with_listing(self.listing()),
            Answer::No => DialogOutcome::listing(self.listing()),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        common::confirm_help(" Help — Restore List ", "restore list")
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

    fn dialog(selected: usize) -> ConfirmRestoreList {
        ConfirmRestoreList {
            list: CardList::new("List A".into()),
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
                Follow::Listing(Listing::ArchivedLists { selected: 1 })
            ));
        }
    }

    #[test]
    fn y_restores_and_returns_to_the_listing_at_its_row() {
        let mut d = dialog(1);
        let out = d.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(
            out.apply,
            Some(Command::RestoreList { ref list_id }) if *list_id == d.list.id
        ));
        assert!(matches!(
            out.follow,
            Follow::Listing(Listing::ArchivedLists { selected: 1 })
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
