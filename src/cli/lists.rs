//! `tct lists <board>` subcommand: list/create/rename/archive/restore/delete lists.

use super::lookup::{find_list, open_board};
use super::util::{count_active, flag_value, flag_values2, has_flag, required_arg};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::outln;
use crate::plural::count;

const USAGE: &str =
    "Usage: tct lists <board> [--create|--rename|--archive|--restore|--delete|--archived ...]";

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(args, 0, USAGE)?;
    let mut editor = open_board(board_partial, by_id)?;
    let board = editor.board();

    if has_flag(args, "--archived") {
        let archived = editor.archived_lists();
        outln!(
            "Board: {} [{}]  (archived lists: {})",
            board.meta.name,
            board.meta.id,
            archived.len()
        );
        for (i, list) in archived.iter().enumerate() {
            outln!(
                "  {}. [{}]  {}  ({})",
                i + 1,
                list.id,
                list.name,
                count(list.card_ids.len(), "card")
            );
        }
    } else if let Some(name) = flag_value(args, "--create") {
        let board_name = board.meta.name.clone();
        editor.apply(Command::AddList {
            name: name.to_string(),
        })?;
        // Names as stored (tabs expanded, ADR-0030), not as typed.
        let name = editor
            .board()
            .lists
            .last()
            .map_or(name, |l| l.name.as_str());
        outln!("Created list '{name}' on board '{board_name}'.");
    } else if let Some((list_partial, new_name)) = flag_values2(args, "--rename") {
        let list = find_list(&board.lists, list_partial, by_id)?;
        let (list_id, old_name) = (list.id.clone(), list.name.clone());
        editor.apply(Command::RenameList {
            list_id: list_id.clone(),
            name: new_name.to_string(),
        })?;
        let lists = &editor.board().lists;
        let new_name = lists
            .iter()
            .find(|l| l.id == list_id)
            .map_or(new_name, |l| l.name.as_str());
        outln!("Renamed list '{old_name}' to '{new_name}'.");
    } else if let Some(list_partial) = flag_value(args, "--archive") {
        let list = find_list(&board.lists, list_partial, by_id)?;
        let (list_id, name) = (list.id.clone(), list.name.clone());
        editor.apply(Command::ArchiveList { list_id })?;
        outln!("Archived list '{name}'.");
    } else if let Some(list_partial) = flag_value(args, "--restore") {
        let archived = editor.archived_lists();
        let list = find_list(&archived, list_partial, by_id)?;
        editor.apply(Command::RestoreList {
            list_id: list.id.clone(),
        })?;
        outln!("Restored list '{}'.", list.name);
    } else if let Some(list_partial) = flag_value(args, "--delete") {
        let archived = editor.archived_lists();
        let list = find_list(&archived, list_partial, by_id)?;
        editor.delete_archived_list(&list.id)?;
        outln!("Permanently deleted list '{}' and its cards.", list.name);
    } else {
        list_active(board);
    }
    Ok(())
}

/// The default: the board's active lists with their active card counts.
fn list_active(board: &LoadedBoard) {
    outln!("Board: {} [{}]", board.meta.name, board.meta.id);
    if board.lists.is_empty() {
        outln!("  (no lists)");
    }
    for (i, list) in board.lists.iter().enumerate() {
        outln!(
            "  {}. [{}]  {}  ({})",
            i + 1,
            list.id,
            list.name,
            count(count_active(&list.card_ids, &board.cards), "active card")
        );
    }
}
