//! `tct labels <board>` subcommand: list/create/delete/assign/remove board labels.

use super::lookup::{find_board, find_card_in_lists, find_label};
use super::util::{flag_value, flag_values2, label_color_name, lists_and_cards, required_arg};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::model::board::BoardMeta;
use crate::model::label::LabelColor;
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
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::DefineLabel {
            name: name.to_string(),
            color,
        })?;
        outln!("Created label '{name}' on board '{}'.", board.name);
    } else if let Some(label_partial) = flag_value(args, "--delete") {
        let label = find_label(&board.labels, label_partial, by_id)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::DeleteLabel {
            label_id: label.id.clone(),
        })?;
        outln!(
            "Deleted label '{}' from board '{}'.",
            label.name,
            board.name
        );
    } else if let Some((card_partial, label_partial)) = flag_values2(args, "--assign") {
        set_label(&board, card_partial, label_partial, true, by_id)?;
    } else if let Some((card_partial, label_partial)) = flag_values2(args, "--remove") {
        set_label(&board, card_partial, label_partial, false, by_id)?;
    } else {
        list_labels(&board);
    }
    Ok(())
}

/// `--assign` (`assign == true`) or `--remove` a label on a card; a no-op
/// that says so when the card already is in that state.
fn set_label(
    board: &BoardMeta,
    card_partial: &str,
    label_partial: &str,
    assign: bool,
    by_id: bool,
) -> anyhow::Result<()> {
    let label = find_label(&board.labels, label_partial, by_id)?;
    let (lists, all_cards) = lists_and_cards(board);
    let (_, card) = find_card_in_lists(&lists, &all_cards, card_partial, false, by_id)?;
    let (label_name, card_title) = (&label.name, &card.title);
    if card.label_ids.contains(&label.id) == assign {
        if assign {
            outln!("Label '{label_name}' already assigned to card '{card_title}'.");
        } else {
            outln!("Label '{label_name}' is not assigned to card '{card_title}'.");
        }
        return Ok(());
    }
    let mut editor = BoardEditor::load(&board.id)?;
    editor.apply(Command::ToggleLabel {
        card_id: card.id.clone(),
        label_id: label.id.clone(),
    })?;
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
