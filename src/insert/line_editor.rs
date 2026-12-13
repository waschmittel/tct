//! Single-line text-input insert handlers (titles, names, items).
//!
//! All share the [`LineInput`](super::line_input::LineInput) primitive
//! and differ only in:
//! - what surface they render on (`BoardView`, `BoardSelector`,
//!   `CardDetail`),
//! - the popup title,
//! - what command (or side effect) they emit on confirm.

use crossterm::event::KeyEvent;

use super::line_input::{LineInput, LineKey};
use super::{InsertHandler, InsertOutcome, InsertSideEffect, InsertSurface};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::dialog::confirm_merge_label::ConfirmMergeLabel;
use crate::dialog::label_manager::LabelManager;
use crate::model::id::{CardId, LabelId, ListId};
use crate::model::label::LabelColor;

// ── Helpers ──────────────────────────────────────────────────────────

/// The [`InsertHandler`] accessors every line editor implements alike, over
/// its `input: LineInput` field.
macro_rules! line_input_accessors {
    () => {
        fn line_input(&self) -> Option<&LineInput> {
            Some(&self.input)
        }
        fn line_input_mut(&mut self) -> Option<&mut LineInput> {
            Some(&mut self.input)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    };
}

/// Feed `key` to `input`. `Enter` on non-blank text yields `confirm(text)`
/// (trimmed); `Esc`, or `Enter` on blank text, yields `abort()`; any other key
/// keeps editing.
fn handle_line_key(
    input: &mut LineInput,
    key: KeyEvent,
    confirm: impl FnOnce(String) -> InsertOutcome,
    abort: impl FnOnce() -> InsertOutcome,
) -> InsertOutcome {
    match input.handle_key(key) {
        LineKey::Confirm => match input.trimmed() {
            text if text.is_empty() => abort(),
            text => confirm(text),
        },
        LineKey::Cancel => abort(),
        LineKey::Edited | LineKey::Ignored => InsertOutcome::Stay,
    }
}

fn cancel() -> InsertOutcome {
    InsertOutcome::Cancel
}

/// The Label Manager the label-name editors return to, with `selected_idx` selected.
fn label_manager(selected_idx: usize, from_picker: bool) -> Box<LabelManager> {
    Box::new(LabelManager {
        selected_idx,
        from_picker,
    })
}

// ── NewBoardName ─────────────────────────────────────────────────────

pub struct NewBoardName {
    pub input: LineInput,
}
impl NewBoardName {
    pub fn new() -> Self {
        Self {
            input: LineInput::new(),
        }
    }
}
impl InsertHandler for NewBoardName {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |name| {
                InsertOutcome::ConfirmSideEffect(Box::new(InsertSideEffect::CreateBoard { name }))
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardSelector
    }
    fn title(&self) -> &str {
        "New Board"
    }
    line_input_accessors!();
}

// ── RenameBoard ──────────────────────────────────────────────────────

pub struct RenameBoard {
    pub input: LineInput,
}
impl RenameBoard {
    pub fn new(current: &str) -> Self {
        Self {
            input: LineInput::with_initial(current),
        }
    }
}
impl InsertHandler for RenameBoard {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |new_name| {
                InsertOutcome::ConfirmSideEffect(Box::new(InsertSideEffect::RenameSelectedBoard {
                    new_name,
                }))
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardSelector
    }
    fn title(&self) -> &str {
        "Rename Board"
    }
    line_input_accessors!();
}

// ── NewCardTitle ─────────────────────────────────────────────────────

pub struct NewCardTitle {
    pub input: LineInput,
}
impl NewCardTitle {
    pub fn new() -> Self {
        Self {
            input: LineInput::new(),
        }
    }
}
impl InsertHandler for NewCardTitle {
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |title| match board.and_then(|b| b.lists.get(b.selected_list)) {
                Some(list) => InsertOutcome::Confirm(Command::AddCard {
                    list_id: list.id.clone(),
                    title,
                }),
                None => InsertOutcome::Cancel,
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardView
    }
    fn title(&self) -> &str {
        "New Card"
    }
    line_input_accessors!();
}

// ── EditCardTitle (over the board view or the card detail) ─────────────

pub struct EditCardTitle {
    pub input: LineInput,
    pub surface: InsertSurface,
    pub card_id: CardId,
}
impl EditCardTitle {
    pub fn new(card_id: CardId, current: &str, surface: InsertSurface) -> Self {
        Self {
            input: LineInput::with_initial(current),
            surface,
            card_id,
        }
    }
}
impl InsertHandler for EditCardTitle {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |title| {
                InsertOutcome::Confirm(Command::EditCardTitle {
                    card_id: self.card_id.clone(),
                    title,
                })
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        self.surface
    }
    fn title(&self) -> &str {
        "Edit Card Title"
    }
    line_input_accessors!();
}

// ── NewListName ──────────────────────────────────────────────────────

pub struct NewListName {
    pub input: LineInput,
}
impl NewListName {
    pub fn new() -> Self {
        Self {
            input: LineInput::new(),
        }
    }
}
impl InsertHandler for NewListName {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |name| InsertOutcome::Confirm(Command::AddList { name }),
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardView
    }
    fn title(&self) -> &str {
        "New List"
    }
    line_input_accessors!();
}

// ── RenameList ───────────────────────────────────────────────────────

pub struct RenameList {
    pub input: LineInput,
    pub list_id: ListId,
}
impl RenameList {
    pub fn new(list_id: ListId, current: &str) -> Self {
        Self {
            input: LineInput::with_initial(current),
            list_id,
        }
    }
}
impl InsertHandler for RenameList {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |name| {
                InsertOutcome::Confirm(Command::RenameList {
                    list_id: self.list_id.clone(),
                    name,
                })
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardView
    }
    fn title(&self) -> &str {
        "Rename List"
    }
    line_input_accessors!();
}

// ── NewChecklistItem ─────────────────────────────────────────────────

pub struct NewChecklistItem {
    pub input: LineInput,
    pub card_id: CardId,
}
impl NewChecklistItem {
    pub fn new(card_id: CardId) -> Self {
        Self {
            input: LineInput::new(),
            card_id,
        }
    }
}
impl InsertHandler for NewChecklistItem {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |text| {
                InsertOutcome::Confirm(Command::AddChecklistItem {
                    card_id: self.card_id.clone(),
                    text,
                })
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::CardDetail
    }
    fn title(&self) -> &str {
        "New Item"
    }
    line_input_accessors!();
}

// ── EditChecklistItem ────────────────────────────────────────────────

pub struct EditChecklistItem {
    pub input: LineInput,
    pub card_id: CardId,
    pub item_idx: usize,
}
impl EditChecklistItem {
    pub fn new(card_id: CardId, item_idx: usize, current: &str) -> Self {
        Self {
            input: LineInput::with_initial(current),
            card_id,
            item_idx,
        }
    }
}
impl InsertHandler for EditChecklistItem {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        handle_line_key(
            &mut self.input,
            key,
            |text| {
                InsertOutcome::Confirm(Command::EditChecklistItem {
                    card_id: self.card_id.clone(),
                    item_idx: self.item_idx,
                    text,
                })
            },
            cancel,
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::CardDetail
    }
    fn title(&self) -> &str {
        "Edit Item"
    }
    line_input_accessors!();
}

// ── NewLabelName ─────────────────────────────────────────────────────

pub struct NewLabelName {
    pub input: LineInput,
    /// Label index to keep selected in the LabelManager follow-up
    /// (set by the dispatcher after confirm — appended).
    pub label_selected_idx: usize,
    /// Threaded through so the reopened LabelManager still returns to
    /// the LabelPicker on close.
    pub from_picker: bool,
}
impl NewLabelName {
    pub fn new(from_picker: bool) -> Self {
        Self {
            input: LineInput::new(),
            label_selected_idx: 0,
            from_picker,
        }
    }
}
impl InsertHandler for NewLabelName {
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> InsertOutcome {
        let (selected_idx, from_picker) = (self.label_selected_idx, self.from_picker);
        handle_line_key(
            &mut self.input,
            key,
            |name| {
                let color = board
                    .map(|b| {
                        let existing: Vec<_> = b.meta.labels.iter().map(|l| l.color).collect();
                        LabelColor::generate_pastel(&existing)
                    })
                    .unwrap_or(LabelColor::Red);
                // The new label is appended: select the slot behind the existing ones.
                let new_idx = board.map_or(0, |b| b.meta.labels.len());
                InsertOutcome::ConfirmAndOpenDialog(
                    Command::DefineLabel { name, color },
                    label_manager(new_idx, from_picker),
                )
            },
            || InsertOutcome::OpenDialog(label_manager(selected_idx, from_picker)),
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardView
    }
    fn title(&self) -> &str {
        "New Label"
    }
    line_input_accessors!();
}

// ── EditLabelName ────────────────────────────────────────────────────

pub struct EditLabelName {
    pub input: LineInput,
    pub label_id: LabelId,
    pub label_idx: usize,
    /// Threaded through so the reopened LabelManager still returns to
    /// the LabelPicker on close.
    pub from_picker: bool,
}
impl EditLabelName {
    pub fn new(label_id: LabelId, label_idx: usize, current: &str, from_picker: bool) -> Self {
        Self {
            input: LineInput::with_initial(current),
            label_id,
            label_idx,
            from_picker,
        }
    }
}
impl InsertHandler for EditLabelName {
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> InsertOutcome {
        let (label_id, label_idx, from_picker) = (&self.label_id, self.label_idx, self.from_picker);
        handle_line_key(
            &mut self.input,
            key,
            |name| {
                let name_taken = board.is_some_and(|b| {
                    b.meta
                        .labels
                        .iter()
                        .any(|l| l.id != *label_id && l.name == name)
                });
                // Renaming onto another label's name merges the two, so ask first.
                if name_taken {
                    return InsertOutcome::OpenDialog(Box::new(ConfirmMergeLabel {
                        label_id: label_id.clone(),
                        label_idx,
                        name,
                        from_picker,
                    }));
                }
                InsertOutcome::ConfirmAndOpenDialog(
                    Command::RenameLabel {
                        label_id: label_id.clone(),
                        name,
                    },
                    label_manager(label_idx, from_picker),
                )
            },
            || InsertOutcome::OpenDialog(label_manager(label_idx, from_picker)),
        )
    }
    fn surface(&self) -> InsertSurface {
        InsertSurface::BoardView
    }
    fn title(&self) -> &str {
        "Rename Label"
    }
    line_input_accessors!();
}
