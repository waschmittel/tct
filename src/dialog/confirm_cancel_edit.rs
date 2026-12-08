//! Discard-changes prompt shown when leaving the description editor
//! with unsaved changes.

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::common::{self, Answer};
use super::{Dialog, DialogHelp, DialogOutcome, DialogSideEffect};
use crate::app::LoadedBoard;

pub struct ConfirmCancelEdit;

impl Dialog for ConfirmCancelEdit {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, _accent: Color) {
        common::render_confirm(frame, area, "Discard Changes", "Discard unsaved changes?");
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        match Answer::of(key) {
            Answer::Yes => DialogOutcome::side_effect(DialogSideEffect::DiscardDescriptionEdit),
            Answer::No => DialogOutcome::side_effect(DialogSideEffect::ResumeDescriptionEdit),
            Answer::Help => DialogOutcome::help(),
            Answer::Other => DialogOutcome::stay(),
        }
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Discard Changes ",
            rows: vec![("y", "discard changes"), ("n / esc", "keep editing")],
        })
    }
}
