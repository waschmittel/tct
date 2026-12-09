//! `tct boards` subcommand: list/create/archive/restore/delete boards.

use super::lookup::{find_archived_board, find_board};
use super::util::{board_summary_counts, flag_value, has_flag};
use crate::board_directory;
use crate::board_editor::BoardEditor;
use crate::outln;
use crate::plural::count;

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    if has_flag(args, "--archived") {
        list_archived()?;
    } else if let Some(name) = flag_value(args, "--create") {
        let meta = board_directory::create(name.to_string())?;
        outln!("Created board '{}'.", meta.name);
    } else if let Some(partial) = flag_value(args, "--archive") {
        let board = find_board(partial, by_id)?;
        board_directory::archive(&board.id)?;
        outln!("Archived board '{}'.", board.name);
    } else if let Some(partial) = flag_value(args, "--restore") {
        let board = find_archived_board(partial, by_id)?;
        board_directory::restore(&board.id)?;
        outln!("Restored board '{}'.", board.name);
    } else if let Some(partial) = flag_value(args, "--delete") {
        let board = find_archived_board(partial, by_id)?;
        board_directory::delete(&board.id)?;
        outln!("Permanently deleted board '{}'.", board.name);
    } else {
        list_active()?;
    }
    Ok(())
}

fn list_archived() -> anyhow::Result<()> {
    let boards = board_directory::list_archived()?;
    if boards.is_empty() {
        outln!("No archived boards.");
        return Ok(());
    }
    outln!("Archived boards ({}):", boards.len());
    for board in &boards {
        outln!("  [{}]  {}", board.id, board.name);
    }
    Ok(())
}

/// The default: active boards with their list and active card counts.
fn list_active() -> anyhow::Result<()> {
    let boards = board_directory::list()?;
    if boards.is_empty() {
        outln!("No active boards.");
        return Ok(());
    }
    outln!("Active boards ({}):", boards.len());
    for meta in boards {
        let editor = BoardEditor::from_meta(meta)?;
        let board = &editor.board().meta;
        let (lists, total_cards) = board_summary_counts(editor.board());
        outln!(
            "  [{}]  {:<30} {}, {}",
            board.id,
            board.name,
            count(lists, "list"),
            count(total_cards, "active card")
        );
    }
    Ok(())
}
