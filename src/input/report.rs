//! The toast for a command the TUI confirmed (ADR-0033): one text per
//! command, whichever insert or dialog sent it, shown once it landed. A
//! failure never reaches here — the failure policy toasts it (ADR-0031).

use crate::app::{App, LoadedBoard};
use crate::command::Command;
use crate::model::id::CardId;
use crate::tabs;

/// Applies `cmd` and toasts what it did.
pub(super) fn apply(app: &mut App, cmd: Command) -> anyhow::Result<()> {
    // Named before it runs: a deleted label has no name afterwards.
    let report = app.board().and_then(|board| of(board, &cmd));
    app.apply(cmd)?;
    if let Some(report) = report {
        app.set_status(report);
    }
    Ok(())
}

/// The toast for `cmd` on `board` as it is before the command; `None` for
/// commands whose effect shows for itself (toggles, moves).
fn of(board: &LoadedBoard, cmd: &Command) -> Option<String> {
    let card = |id: &CardId| board.cards.get(id).map_or("card", |c| c.title.as_str());
    let list = |id| {
        let list = board.meta.lists.iter().find(|l| &l.id == id);
        list.map_or("list", |l| l.name.as_str())
    };
    let report = match cmd {
        Command::AddCard { title, .. } => format!("Added card '{title}'"),
        Command::EditCardTitle { title, .. } => format!("Renamed card to '{title}'"),
        Command::EditCardDescription { card_id, .. } => {
            format!("Saved description of '{}'", card(card_id))
        }
        Command::SetDueDate { card_id, date } => {
            format!("Due date of '{}' set to {date}", card(card_id))
        }
        Command::ClearDueDate { card_id } => format!("Cleared due date of '{}'", card(card_id)),
        Command::ArchiveCard { card_id } => format!("Archived card '{}'", card(card_id)),
        Command::RestoreCard { card_id } => format!("Restored card '{}'", card(card_id)),
        Command::DeleteHistoryEntry { .. } => "Deleted history entry".into(),
        Command::AddChecklistItem { text, .. } => format!("Added item '{text}'"),
        Command::EditChecklistItem { text, .. } => format!("Saved item '{text}'"),
        Command::AddList { name } => format!("Added list '{name}'"),
        Command::RenameList { name, .. } => format!("Renamed list to '{name}'"),
        Command::ArchiveList { list_id } => format!("Archived list '{}'", list(list_id)),
        Command::RestoreList { list_id } => format!("Restored list '{}'", list(list_id)),
        Command::DefineLabel { name, .. } => format!("Created label '{name}'"),
        Command::DeleteLabel { label_id } => {
            let label = board.meta.labels.iter().find(|l| &l.id == label_id)?;
            format!("Deleted label '{}'", label.name)
        }
        // Renaming onto another label's name merges the two; a plain rename
        // shows in the Label Manager it returns to.
        Command::RenameLabel { label_id, name } => {
            // As the command compares (ADR-0030).
            let name = tabs::expand(name);
            let merges = board
                .meta
                .labels
                .iter()
                .any(|l| &l.id != label_id && l.name == name);
            if !merges {
                return None;
            }
            format!("Merged into label '{name}'")
        }
        Command::SetLabelColor { color, .. } => {
            format!("Label color set to {}", color.display_name())
        }
        _ => return None,
    };
    Some(report)
}
