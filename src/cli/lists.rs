//! `tct lists <board>` subcommand: list/create/rename/archive/restore/delete lists.

use super::lookup::{find_board, find_list};
use super::util::{
    count_active, flag_value, flag_values2, has_flag, lists_and_cards, required_arg,
};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::model::board::BoardMeta;
use crate::outln;

const USAGE: &str =
    "Usage: tct lists <board> [--create|--rename|--archive|--restore|--delete|--archived ...]";

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(args, 0, USAGE)?;
    let board = find_board(board_partial, by_id)?;

    if has_flag(args, "--archived") {
        let archived = BoardEditor::load(&board.id)?.archived_lists();
        outln!(
            "Board: {} [{}]  (archived lists: {})",
            board.name,
            board.id,
            archived.len()
        );
        for (i, list) in archived.iter().enumerate() {
            outln!(
                "  {}. [{}]  {}  ({} cards)",
                i + 1,
                list.id,
                list.name,
                list.card_ids.len()
            );
        }
    } else if let Some(name) = flag_value(args, "--create") {
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::AddList {
            name: name.to_string(),
        })?;
        outln!("Created list '{}' on board '{}'.", name, board.name);
    } else if let Some((list_partial, new_name)) = flag_values2(args, "--rename") {
        let (lists, _) = lists_and_cards(&board);
        let list = find_list(&lists, list_partial, by_id)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::RenameList {
            list_id: list.id.clone(),
            name: new_name.to_string(),
        })?;
        outln!("Renamed list '{}' to '{new_name}'.", list.name);
    } else if let Some(list_partial) = flag_value(args, "--archive") {
        let (lists, _) = lists_and_cards(&board);
        let list = find_list(&lists, list_partial, by_id)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::ArchiveList {
            list_id: list.id.clone(),
        })?;
        outln!("Archived list '{}'.", list.name);
    } else if let Some(list_partial) = flag_value(args, "--restore") {
        let mut editor = BoardEditor::load(&board.id)?;
        let archived = editor.archived_lists();
        let list = find_list(&archived, list_partial, by_id)?;
        editor.apply(Command::RestoreList {
            list_id: list.id.clone(),
        })?;
        outln!("Restored list '{}'.", list.name);
    } else if let Some(list_partial) = flag_value(args, "--delete") {
        let mut editor = BoardEditor::load(&board.id)?;
        let archived = editor.archived_lists();
        let list = find_list(&archived, list_partial, by_id)?;
        editor.delete_archived_list(&list.id, &list.card_ids)?;
        outln!("Permanently deleted list '{}' and its cards.", list.name);
    } else {
        list_active(&board);
    }
    Ok(())
}

/// The default: the board's active lists with their active card counts.
fn list_active(board: &BoardMeta) {
    let (lists, all_cards) = lists_and_cards(board);
    outln!("Board: {} [{}]", board.name, board.id);
    if lists.is_empty() {
        outln!("  (no lists)");
    }
    for (i, list) in lists.iter().enumerate() {
        outln!(
            "  {}. [{}]  {}  ({} active cards)",
            i + 1,
            list.id,
            list.name,
            count_active(&list.card_ids, &all_cards)
        );
    }
}
