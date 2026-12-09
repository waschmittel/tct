//! `tct labels <board>` subcommand: list/create/delete/assign/remove board labels.
//!
//! Labels live in `board.json`, so only the commands that change something
//! load the board's Cards (a corrupt card file does not hide the labels).

use super::lookup::{find_board, find_card, find_label};
use super::util::{flag_value, flag_values2, label_color_name, required_arg};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::model::board::BoardMeta;
use crate::model::label::{Label, LabelColor};
use crate::outln;

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(
        args,
        0,
        "Usage: tct labels <board> [--create|--delete|--assign|--remove ...]",
    )?;
    let board = find_board(board_partial, by_id)?;

    if let Some(name) = flag_value(args, "--create") {
        let existing: Vec<_> = board.labels.iter().map(|l| l.color).collect();
        let color = LabelColor::generate_pastel(&existing);
        let board_name = board.name.clone();
        let mut editor = BoardEditor::from_meta(board)?;
        editor.apply(Command::DefineLabel {
            name: name.to_string(),
            color,
        })?;
        // The name as stored (tabs expanded, ADR-0030), not as typed.
        let labels = &editor.board().meta.labels;
        let name = labels.last().map_or(name, |l| l.name.as_str());
        outln!("Created label '{name}' on board '{board_name}'.");
    } else if let Some(label_partial) = flag_value(args, "--delete") {
        let label = find_label(&board.labels, label_partial, by_id)?.clone();
        let board_name = board.name.clone();
        BoardEditor::from_meta(board)?.apply(Command::DeleteLabel { label_id: label.id })?;
        outln!("Deleted label '{}' from board '{board_name}'.", label.name);
    } else if let Some((card_partial, label_partial)) = flag_values2(args, "--assign") {
        set_label(board, card_partial, label_partial, true, by_id)?;
    } else if let Some((card_partial, label_partial)) = flag_values2(args, "--remove") {
        set_label(board, card_partial, label_partial, false, by_id)?;
    } else {
        list_labels(&board);
    }
    Ok(())
}

/// `--assign` (`assign == true`) or `--remove` a label on a card; a no-op
/// that says so when the card already is in that state.
fn set_label(
    board: BoardMeta,
    card_partial: &str,
    label_partial: &str,
    assign: bool,
    by_id: bool,
) -> anyhow::Result<()> {
    let Label {
        id: label_id,
        name: label_name,
        ..
    } = find_label(&board.labels, label_partial, by_id)?.clone();
    let mut editor = BoardEditor::from_meta(board)?;
    let (_, card) = find_card(editor.board(), card_partial, by_id)?;
    let (card_id, card_title) = (card.id.clone(), card.title.clone());
    if card.label_ids.contains(&label_id) == assign {
        if assign {
            outln!("Label '{label_name}' already assigned to card '{card_title}'.");
        } else {
            outln!("Label '{label_name}' is not assigned to card '{card_title}'.");
        }
        return Ok(());
    }
    editor.apply(Command::ToggleLabel { card_id, label_id })?;
    if assign {
        outln!("Assigned label '{label_name}' to card '{card_title}'.");
    } else {
        outln!("Removed label '{label_name}' from card '{card_title}'.");
    }
    Ok(())
}

/// The default: every label of the board with its color.
fn list_labels(board: &BoardMeta) {
    outln!(
        "Board: {} [{}]  Labels ({}):",
        board.name,
        board.id,
        board.labels.len()
    );
    if board.labels.is_empty() {
        outln!("  (no labels)");
    }
    for label in &board.labels {
        outln!(
            "  [{}]  {}  ({})",
            label.id,
            label.name,
            label_color_name(&label.color)
        );
    }
}
