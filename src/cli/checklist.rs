//! `tct checklist <board> <card>` subcommand.

use anyhow::{Context, bail};

use super::lookup::{find_card, open_board};
use super::util::{check_mark, flag_value, fmt_progress, required_arg};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::model::card::Card;
use crate::outln;
use crate::plural::count;

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(
        args,
        0,
        "Usage: tct checklist <board> <card> [--add|--toggle|--delete ...]",
    )?;
    let card_partial = required_arg(args, 1, "Missing required argument: card name")?;

    let mut editor = open_board(board_partial, by_id)?;
    let find = |editor: &BoardEditor| {
        find_card(editor.board(), card_partial, by_id).map(|(_, card)| card.clone())
    };

    if let Some(text) = flag_value(args, "--add") {
        let card = find(&editor)?;
        editor.apply(Command::AddChecklistItem {
            card_id: card.id.clone(),
            text: text.to_string(),
        })?;
        // The item as stored (tabs expanded, ADR-0030), not as typed.
        let stored = editor.board().cards.get(&card.id);
        let text = stored
            .and_then(|c| c.checklist.last())
            .map_or(text, |item| item.text.as_str());
        outln!("Added checklist item '{text}' to card '{}'.", card.title);
    } else if let Some(n_str) = flag_value(args, "--toggle") {
        let n = parse_item_number(n_str)?;
        let card = find(&editor)?;
        let idx = item_index(n, &card)?;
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
        let card = find(&editor)?;
        let idx = item_index(n, &card)?;
        editor.apply(Command::RemoveChecklistItem {
            card_id: card.id.clone(),
            item_idx: idx,
        })?;
        outln!("Deleted checklist item '{}'.", card.checklist[idx].text);
    } else {
        let card = find(&editor)?;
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
        bail!("Index {n} out of range (card has {})", count(total, "item"));
    }
    Ok(idx)
}
