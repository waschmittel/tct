//! Actions offered by more than one keymap. Board view and card detail both
//! act on the selected card and show the same board settings; the `surface`
//! argument says which of the two the opened input renders over.

use crate::app::{App, AppMode};
use crate::command::Command;
use crate::dialog::{
    card_history::CardHistory, confirm_clear_due_date::ConfirmClearDueDate,
    label_manager::LabelManager, label_picker::LabelPicker,
};
use crate::insert::{InsertSurface, date_picker::DatePicker, line_editor};

/// The date picker's text form of a due date.
const DUE_DATE_FORMAT: &str = "%Y-%m-%d";

pub(super) fn open_help(app: &mut App) {
    app.remember_return_mode();
    app.mode = AppMode::Help;
}

pub(super) fn edit_title(app: &mut App, surface: InsertSurface) {
    let Some(card) = app.board().and_then(|b| b.current_card()) else {
        return;
    };
    let handler = line_editor::EditCardTitle::new(card.id.clone(), &card.title, surface);
    app.start_insert(Box::new(handler));
}

pub(super) fn edit_description(app: &mut App) {
    if let Some(card) = app.board().and_then(|b| b.current_card()).cloned() {
        app.edit_description(&card);
    }
}

pub(super) fn open_label_picker(app: &mut App) {
    if has_selected_card(app) {
        app.open_dialog(Box::new(LabelPicker { selected_idx: 0 }));
    }
}

pub(super) fn open_label_manager(app: &mut App) {
    app.open_dialog(Box::new(LabelManager {
        selected_idx: 0,
        from_picker: false,
    }));
}

pub(super) fn set_due_date(app: &mut App, surface: InsertSurface) {
    let Some(card) = app.board().and_then(|b| b.current_card()) else {
        return;
    };
    let current = card
        .due_date
        .map(|d| d.format(DUE_DATE_FORMAT).to_string())
        .unwrap_or_default();
    let picker = DatePicker::new(card.id.clone(), &current, surface);
    app.start_insert(Box::new(picker));
}

/// Asks first; a card without a due date has nothing to clear.
pub(super) fn confirm_clear_due_date(app: &mut App) {
    let has_due_date = app
        .board()
        .and_then(|b| b.current_card())
        .is_some_and(|c| c.due_date.is_some());
    if has_due_date {
        app.open_dialog(Box::new(ConfirmClearDueDate));
    }
}

pub(super) fn open_card_history(app: &mut App) {
    if has_selected_card(app) {
        app.open_dialog(Box::new(CardHistory::new()));
    }
}

pub(super) fn toggle_created_date(app: &mut App) -> anyhow::Result<()> {
    let Some(board) = app.board() else {
        return Ok(());
    };
    let show = !board.meta.show_created_date;
    app.apply(Command::SetShowCreatedDate { show })?;
    app.set_status(format!("Created dates {}", shown_or_hidden(show)));
    Ok(())
}

pub(super) fn toggle_updated_date(app: &mut App) -> anyhow::Result<()> {
    let Some(board) = app.board() else {
        return Ok(());
    };
    let show = !board.meta.show_updated_date;
    app.apply(Command::SetShowUpdatedDate { show })?;
    app.set_status(format!("Updated dates {}", shown_or_hidden(show)));
    Ok(())
}

fn shown_or_hidden(show: bool) -> &'static str {
    if show { "shown" } else { "hidden" }
}

pub(super) fn has_selected_card(app: &App) -> bool {
    app.board().is_some_and(|b| b.current_card_id().is_some())
}
