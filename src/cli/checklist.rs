//! `tct checklist <board> <card>` subcommand.

use anyhow::{Context, bail};

use super::lookup::{find_board, find_card_in_lists};
use super::util::{check_mark, flag_value, fmt_progress, lists_and_cards, required_arg};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::model::card::Card;
use crate::outln;

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(
        args,
        0,
        "Usage: tct checklist <board> <card> [--add|--toggle|--delete ...]",
    )?;
    let card_partial = required_arg(args, 1, "Missing required argument: card name")?;

    let board = find_board(board_partial, by_id)?;
    let (lists, all_cards) = lists_and_cards(&board);
    let find_card = || find_card_in_lists(&lists, &all_cards, card_partial, false, by_id);

    if let Some(text) = flag_value(args, "--add") {
        let (_, card) = find_card()?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::AddChecklistItem {
            card_id: card.id,
            text: text.to_string(),
        })?;
        outln!("Added checklist item '{}' to card '{}'.", text, card.title);
    } else if let Some(n_str) = flag_value(args, "--toggle") {
        let n = parse_item_number(n_str)?;
        let (_, card) = find_card()?;
        let idx = item_index(n, &card)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::ToggleChecklistItem {
            card_id: card.id.clone(),
            item_idx: idx,
        })?;
        let done = editor
            .board()
            .cards
            .get(&card.id)
            .and_then(|c| c.checklist.get(idx))
            .is_some_and(|item| item.completed);
        let state = if done { "done" } else { "undone" };
        outln!(
            "Toggled item {n} ('{}') → {state}.",
            card.checklist[idx].text
        );
    } else if let Some(n_str) = flag_value(args, "--delete") {
        let n = parse_item_number(n_str)?;
        let (_, card) = find_card()?;
        let idx = item_index(n, &card)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::RemoveChecklistItem {
            card_id: card.id.clone(),
            item_idx: idx,
        })?;
        outln!("Deleted checklist item '{}'.", card.checklist[idx].text);
    } else {
        let (_, card) = find_card()?;
        outln!("Card: {}  Checklist: {}", card.title, fmt_progress(&card));
        if card.checklist.is_empty() {
            outln!("  (no items)");
        }
        for (i, item) in card.checklist.iter().enumerate() {
            outln!("  {}. [{}] {}", i + 1, check_mark(item), item.text);
        }
    }
    Ok(())
}

/// The 1-based item number as given on the command line.
fn parse_item_number(n_str: &str) -> anyhow::Result<usize> {
    n_str
        .parse()
        .context("Item index must be a positive integer")
}

/// The 0-based index of item number `n` on `card`.
fn item_index(n: usize, card: &Card) -> anyhow::Result<usize> {
    let idx = n
        .checked_sub(1)
        .ok_or_else(|| anyhow::anyhow!("Index must be >= 1"))?;
    let total = card.checklist.len();
    if idx >= total {
        bail!("Index {n} out of range (card has {total} items)");
    }
    Ok(idx)
}
