//! The toast for a command the TUI applied (ADR-0033): one text per
//! command, whichever key, insert or dialog sent it, shown once it landed.
//! `apply` is the TUI's only way to run a command on the open board (a test
//! below pins it). A failure never reaches here — the failure policy toasts
//! it (ADR-0031).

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
/// commands whose effect shows for itself (toggles, moves). No `_` arm: a
/// new command has to decide here.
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
        // Stamps toggled off leave nothing on screen that shows the toggle.
        Command::SetShowCreatedDate { show } => format!("Created dates {}", shown_or_hidden(*show)),
        Command::SetShowUpdatedDate { show } => format!("Updated dates {}", shown_or_hidden(*show)),
        Command::SetFocusEditor { on: true } => "Descriptions open full screen".to_string(),
        Command::SetFocusEditor { on: false } => "Descriptions open in the popup".to_string(),
        Command::SetTocPinned { pinned: true } => "Outline pinned".to_string(),
        Command::SetTocPinned { pinned: false } => "Outline shown while navigating".to_string(),
        Command::ToggleChecklistItem { .. }
        | Command::RemoveChecklistItem { .. }
        | Command::ReorderChecklistItem { .. }
        | Command::ToggleLabel { .. }
        | Command::MoveCard { .. }
        | Command::MoveList { .. }
        | Command::ReorderLabels { .. } => return None,
        // Board Directory operations run on a board the App has not loaded;
        // they report as side effects (ADR-0033).
        Command::ArchiveBoard { .. }
        | Command::RestoreBoard { .. }
        | Command::RenameBoard { .. }
        | Command::SetAccentColor { .. }
        | Command::SetNewCardPosition { .. } => return None,
    };
    Some(report)
}

fn shown_or_hidden(show: bool) -> &'static str {
    if show { "shown" } else { "hidden" }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// The TUI applies commands only through `apply` above, so no command
    /// toasts a text of its own or before it landed. Test code may set up
    /// state directly; `App::apply` (in `app.rs`, not scanned) is the hand-off
    /// to the Board Editor.
    #[test]
    fn the_tui_applies_commands_only_here() {
        let needle = concat!(".", "apply(");
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut paths = ["input", "dialog", "insert", "ui", "app"]
            .map(|d| src.join(d))
            .to_vec();
        let mut offenders = Vec::new();
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            let is_test = path.iter().any(|c| c.to_string_lossy().contains("tests"));
            if is_test
                || path.ends_with("input/report.rs")
                || path.extension() != Some("rs".as_ref())
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Inline test modules come last.
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            if code.contains(needle) {
                offenders.push(path);
            }
        }
        assert!(
            offenders.is_empty(),
            "applied outside report.rs: {offenders:?}"
        );
    }
}
