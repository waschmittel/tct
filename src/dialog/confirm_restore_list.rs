//! Confirmation dialog before restoring an archived list.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::archived_lists::ArchivedLists;
use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::list::CardList;

/// Carries the Archived Lists listing it was opened from, to return to it.
pub struct ConfirmRestoreList {
    pub list: CardList,
    pub lists: Vec<CardList>,
    pub selected: usize,
}

impl Dialog for ConfirmRestoreList {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        let message = format!("Restore list '{}'?", self.list.name);
        common::render_confirm(frame, area, "Restore List", &message);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => {
                let (lists, selected) = common::without_selected(&self.lists, self.selected);
                DialogOutcome::apply(Command::RestoreList {
                    list_id: self.list.id.clone(),
                })
                .with_status(format!("Restored list '{}'", self.list.name))
                .with_follow(ArchivedLists::reopen_or_close(lists, selected))
            }
            Answer::No => ArchivedLists::reopen_or_close(self.lists.clone(), self.selected).into(),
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
    use crossterm::event::{KeyCode, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    #[test]
    fn n_and_esc_reopen_archived_lists_without_restoring() {
        let list = CardList::new("List A".into());
        let lists = vec![list.clone()];
        for code in [KeyCode::Char('n'), KeyCode::Esc] {
            let mut dialog = ConfirmRestoreList {
                list: list.clone(),
                lists: lists.clone(),
                selected: 0,
            };
            let out = dialog.handle_key(key(code), None);
            assert!(out.apply.is_none());
            assert!(matches!(out.follow, super::super::Follow::Open(_)));
        }
    }

    #[test]
    fn y_applies_restore_command_and_closes_when_empty() {
        let list = CardList::new("List A".into());
        let lists = vec![list.clone()];
        let mut dialog = ConfirmRestoreList {
            list: list.clone(),
            lists,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(out.apply, Some(Command::RestoreList { .. })));
        assert!(matches!(out.follow, super::super::Follow::Close));
        assert_eq!(out.status, Some("Restored list 'List A'".into()));
    }

    #[test]
    fn y_reopens_archived_lists_when_more_lists_remain() {
        let l1 = CardList::new("List 1".into());
        let l2 = CardList::new("List 2".into());
        let lists = vec![l1.clone(), l2.clone()];
        let mut dialog = ConfirmRestoreList {
            list: l1,
            lists,
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('y')), None);
        assert!(matches!(out.apply, Some(Command::RestoreList { .. })));
        assert!(matches!(out.follow, super::super::Follow::Open(_)));
        assert_eq!(out.status, Some("Restored list 'List 1'".into()));
    }

    #[test]
    fn help_and_unrelated_keys() {
        let list = CardList::new("List A".into());
        let mut dialog = ConfirmRestoreList {
            list: list.clone(),
            lists: vec![list],
            selected: 0,
        };
        let out = dialog.handle_key(key(KeyCode::Char('?')), None);
        assert!(matches!(out.follow, super::super::Follow::Help));
        let out = dialog.handle_key(key(KeyCode::Char('z')), None);
        assert!(matches!(out.follow, super::super::Follow::Stay));
        assert!(dialog.help().is_some());
    }
}
