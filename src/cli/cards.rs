//! `tct cards <board>` subcommand: list/show/create/edit/archive/restore/delete cards.

use anyhow::{Context, bail};
use chrono::NaiveDate;

use super::lookup::{find_archived_card, find_board, find_card_in_lists, find_list};
use super::util::{
    active_cards, flag_value, flag_values2, has_flag, lists_and_cards, print_card_detail,
    print_card_line, required_arg,
};
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::export;
use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::list::CardList;
use crate::outln;
use crate::storage::card_store;

const USAGE: &str = "Usage: tct cards <board> [--show|--export|--create|--edit|--archive|--restore|--delete|--list|--archived ...]";

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(args, 0, USAGE)?;
    let board = find_board(board_partial, by_id)?;

    if has_flag(args, "--archived") {
        list_archived(&board)
    } else if let Some(card_partial) = flag_value(args, "--show") {
        let (list, card) = find_active_card(&board, card_partial, by_id)?;
        print_card_detail(&card, &board, &list);
        Ok(())
    } else if let Some(card_partial) = flag_value(args, "--export") {
        export_pdf(args, &board, card_partial, by_id)
    } else if let Some(list_partial) = flag_value(args, "--list") {
        list_one(&board, list_partial, by_id)
    } else if let Some((list_partial, title)) = flag_values2(args, "--create") {
        create(&board, list_partial, title, by_id)
    } else if let Some(card_partial) = flag_value(args, "--edit") {
        edit(args, &board, card_partial, by_id)
    } else if let Some(card_partial) = flag_value(args, "--archive") {
        let (_, card) = find_active_card(&board, card_partial, by_id)?;
        let mut editor = BoardEditor::load(&board.id)?;
        editor.apply(Command::ArchiveCard { card_id: card.id })?;
        outln!("Archived card '{}'.", card.title);
        Ok(())
    } else if let Some(card_partial) = flag_value(args, "--restore") {
        restore(&board, card_partial, by_id)
    } else if let Some(card_partial) = flag_value(args, "--delete") {
        let card = find_archived_card(&board.id, card_partial, by_id)?;
        card_store::delete_card(&board.id, &card.id)?;
        outln!("Permanently deleted card '{}'.", card.title);
        Ok(())
    } else {
        list_all(&board)
    }
}

fn find_active_card(
    board: &BoardMeta,
    card_partial: &str,
    by_id: bool,
) -> anyhow::Result<(CardList, Card)> {
    let (lists, all_cards) = lists_and_cards(board);
    find_card_in_lists(&lists, &all_cards, card_partial, false, by_id)
}

fn list_archived(board: &BoardMeta) -> anyhow::Result<()> {
    let archived = card_store::list_archived_cards(&board.id)?;
    outln!(
        "Board: {} [{}]  (archived cards: {})",
        board.name,
        board.id,
        archived.len()
    );
    for (i, card) in archived.iter().enumerate() {
        let date = card.updated_at.format("%Y-%m-%d");
        outln!(
            "  {}. [{}]  {}  (archived: {})",
            i + 1,
            card.id,
            card.title,
            date
        );
    }
    Ok(())
}

fn export_pdf(
    args: &[String],
    board: &BoardMeta,
    card_partial: &str,
    by_id: bool,
) -> anyhow::Result<()> {
    let (list, card) = find_active_card(board, card_partial, by_id)?;
    let theme = match flag_value(args, "--style") {
        None => export::Theme::default(),
        Some(name) => export::Theme::parse(name)
            .with_context(|| format!("unknown style '{name}' (use mono or color)"))?,
    };
    let cwd = std::env::current_dir().context("cannot read the current directory")?;
    let path = export::path::resolve(
        flag_value(args, "--out").unwrap_or(""),
        &cwd,
        &export::path::default_file_name(&card.title),
    );
    let pdf = export::card_pdf(board, &list.name, &card, theme)?;
    std::fs::write(&path, pdf).with_context(|| format!("cannot write {}", path.display()))?;
    outln!("Exported '{}' to {}", card.title, path.display());
    Ok(())
}

/// The active cards of one list.
fn list_one(board: &BoardMeta, list_partial: &str, by_id: bool) -> anyhow::Result<()> {
    let (lists, all_cards) = lists_and_cards(board);
    let list = find_list(&lists, list_partial, by_id)?;
    let active = active_cards(&list.card_ids, &all_cards);
    outln!(
        "Board: {} [{}]  List: {} [{}]  ({} active cards)",
        board.name,
        board.id,
        list.name,
        list.id,
        active.len()
    );
    for (i, card) in active.iter().enumerate() {
        print_card_line(i + 1, card, &board.labels);
    }
    Ok(())
}

/// The default: all active cards, grouped by list.
fn list_all(board: &BoardMeta) -> anyhow::Result<()> {
    let (lists, all_cards) = lists_and_cards(board);
    outln!("Board: {} [{}]", board.name, board.id);
    for list in &lists {
        let active = active_cards(&list.card_ids, &all_cards);
        outln!(
            "  List: {} [{}]  ({} active cards)",
            list.name,
            list.id,
            active.len()
        );
        for (i, card) in active.iter().enumerate() {
            print_card_line(i + 1, card, &board.labels);
        }
    }
    Ok(())
}

fn create(board: &BoardMeta, list_partial: &str, title: &str, by_id: bool) -> anyhow::Result<()> {
    let (lists, _) = lists_and_cards(board);
    let list = find_list(&lists, list_partial, by_id)?;
    let mut editor = BoardEditor::load(&board.id)?;
    editor.apply(Command::AddCard {
        list_id: list.id.clone(),
        title: title.to_string(),
    })?;
    let new_id = editor
        .last_added_card_id()
        .ok_or_else(|| anyhow::anyhow!("AddCard did not produce a new card id"))?;
    // The title as stored (tabs expanded), not as typed.
    let card_title = editor
        .board()
        .cards
        .get(new_id)
        .map_or(title, |c| c.title.as_str());
    outln!(
        "Created card '{}' in list '{}' on board '{}'.",
        card_title,
        list.name,
        board.name
    );
    Ok(())
}

fn restore(board: &BoardMeta, card_partial: &str, by_id: bool) -> anyhow::Result<()> {
    let card = find_archived_card(&board.id, card_partial, by_id)?;
    let (card_id, title) = (card.id.clone(), card.title.clone());
    let mut editor = BoardEditor::load(&board.id)?;
    // Insert the archived card into the loaded board so RestoreCard can
    // find it; the editor will reattach it to a list.
    editor.with_extra_card(card);
    editor.apply(Command::RestoreCard { card_id })?;
    outln!("Restored card '{title}'.");
    Ok(())
}

fn edit(args: &[String], board: &BoardMeta, card_partial: &str, by_id: bool) -> anyhow::Result<()> {
    let (_, card) = find_active_card(board, card_partial, by_id)?;
    let card_id = card.id;

    let new_title = flag_value(args, "--title");
    let new_desc = flag_value(args, "--description");
    let new_due = flag_value(args, "--due");

    if new_title.is_none() && new_desc.is_none() && new_due.is_none() {
        bail!("cards --edit requires at least one of: --title, --description, --due");
    }

    // Validate the due date before any mutation.
    let due_change = new_due.map(parse_due).transpose()?;

    let mut editor = BoardEditor::load(&board.id)?;
    if let Some(t) = new_title {
        editor.apply(Command::EditCardTitle {
            card_id: card_id.clone(),
            title: t.to_string(),
        })?;
    }
    if let Some(d) = new_desc {
        editor.apply(Command::EditCardDescription {
            card_id: card_id.clone(),
            body: d.to_string(),
            cursor: None,
        })?;
    }
    match due_change {
        Some(Some(date)) => editor.apply(Command::SetDueDate {
            card_id: card_id.clone(),
            date,
        })?,
        Some(None) => editor.apply(Command::ClearDueDate {
            card_id: card_id.clone(),
        })?,
        None => {}
    }
    let title = editor
        .board()
        .cards
        .get(&card_id)
        .map_or("", |c| c.title.as_str());
    outln!("Updated card '{title}'.");
    Ok(())
}

/// `--due` value: a date, or `none` to clear it.
fn parse_due(value: &str) -> anyhow::Result<Option<NaiveDate>> {
    if value == "none" {
        return Ok(None);
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map(Some)
        .context("Invalid date format. Use YYYY-MM-DD or 'none'.")
}
