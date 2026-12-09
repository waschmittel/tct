//! `tct cards <board>` subcommand: list/show/create/edit/archive/restore/delete cards.

use anyhow::{Context, bail};
use chrono::NaiveDate;

use super::lookup::{find_archived_card, find_card, find_list, open_board};
use super::util::{
    active_cards, flag_value, flag_values2, has_flag, print_card_detail, print_card_line,
    required_arg,
};
use crate::app::LoadedBoard;
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::export;
use crate::outln;
use crate::plural::count;

const USAGE: &str = "Usage: tct cards <board> [--show|--export|--create|--edit|--archive|--restore|--delete|--list|--archived ...]";

pub(super) fn run(args: &[String], by_id: bool) -> anyhow::Result<()> {
    let board_partial = required_arg(args, 0, USAGE)?;
    let mut editor = open_board(board_partial, by_id)?;
    let board = editor.board();

    if has_flag(args, "--archived") {
        list_archived(board);
    } else if let Some(card_partial) = flag_value(args, "--show") {
        let (list, card) = find_card(board, card_partial, by_id)?;
        print_card_detail(card, &board.meta, list);
    } else if let Some(card_partial) = flag_value(args, "--export") {
        export_pdf(args, board, card_partial, by_id)?;
    } else if let Some(list_partial) = flag_value(args, "--list") {
        list_one(board, list_partial, by_id)?;
    } else if let Some((list_partial, title)) = flag_values2(args, "--create") {
        create(&mut editor, list_partial, title, by_id)?;
    } else if let Some(card_partial) = flag_value(args, "--edit") {
        edit(args, &mut editor, card_partial, by_id)?;
    } else if let Some(card_partial) = flag_value(args, "--archive") {
        let (_, card) = find_card(board, card_partial, by_id)?;
        let (card_id, title) = (card.id.clone(), card.title.clone());
        editor.apply(Command::ArchiveCard { card_id })?;
        outln!("Archived card '{title}'.");
    } else if let Some(card_partial) = flag_value(args, "--restore") {
        let card = find_archived_card(board, card_partial, by_id)?;
        let (card_id, title) = (card.id.clone(), card.title.clone());
        editor.apply(Command::RestoreCard { card_id })?;
        outln!("Restored card '{title}'.");
    } else if let Some(card_partial) = flag_value(args, "--delete") {
        let card = find_archived_card(board, card_partial, by_id)?;
        let (card_id, title) = (card.id.clone(), card.title.clone());
        editor.delete_archived_card(&card_id)?;
        outln!("Permanently deleted card '{title}'.");
    } else {
        list_all(board);
    }
    Ok(())
}

fn list_archived(board: &LoadedBoard) {
    let archived = board.archived_cards();
    outln!(
        "Board: {} [{}]  (archived cards: {})",
        board.meta.name,
        board.meta.id,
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
}

fn export_pdf(
    args: &[String],
    board: &LoadedBoard,
    card_partial: &str,
    by_id: bool,
) -> anyhow::Result<()> {
    let (list, card) = find_card(board, card_partial, by_id)?;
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
    let pdf = export::card_pdf(&board.meta, &list.name, card, theme)?;
    std::fs::write(&path, pdf).with_context(|| format!("cannot write {}", path.display()))?;
    outln!("Exported '{}' to {}", card.title, path.display());
    Ok(())
}

/// The active cards of one list.
fn list_one(board: &LoadedBoard, list_partial: &str, by_id: bool) -> anyhow::Result<()> {
    let list = find_list(&board.lists, list_partial, by_id)?;
    let active = active_cards(&list.card_ids, &board.cards);
    outln!(
        "Board: {} [{}]  List: {} [{}]  ({})",
        board.meta.name,
        board.meta.id,
        list.name,
        list.id,
        count(active.len(), "active card")
    );
    for (i, card) in active.iter().enumerate() {
        print_card_line(i + 1, card, &board.meta.labels);
    }
    Ok(())
}

/// The default: all active cards, grouped by list.
fn list_all(board: &LoadedBoard) {
    outln!("Board: {} [{}]", board.meta.name, board.meta.id);
    for list in &board.lists {
        let active = active_cards(&list.card_ids, &board.cards);
        outln!(
            "  List: {} [{}]  ({})",
            list.name,
            list.id,
            count(active.len(), "active card")
        );
        for (i, card) in active.iter().enumerate() {
            print_card_line(i + 1, card, &board.meta.labels);
        }
    }
}

fn create(
    editor: &mut BoardEditor,
    list_partial: &str,
    title: &str,
    by_id: bool,
) -> anyhow::Result<()> {
    let list = find_list(&editor.board().lists, list_partial, by_id)?;
    let (list_id, list_name) = (list.id.clone(), list.name.clone());
    editor.apply(Command::AddCard {
        list_id,
        title: title.to_string(),
    })?;
    let new_id = editor
        .last_added_card_id()
        .ok_or_else(|| anyhow::anyhow!("AddCard did not produce a new card id"))?;
    let board = editor.board();
    // The title as stored (tabs expanded), not as typed.
    let card_title = board.cards.get(new_id).map_or(title, |c| c.title.as_str());
    outln!(
        "Created card '{card_title}' in list '{list_name}' on board '{}'.",
        board.meta.name
    );
    Ok(())
}

fn edit(
    args: &[String],
    editor: &mut BoardEditor,
    card_partial: &str,
    by_id: bool,
) -> anyhow::Result<()> {
    let card_id = find_card(editor.board(), card_partial, by_id)?.1.id.clone();

    let new_title = flag_value(args, "--title");
    let new_desc = flag_value(args, "--description");
    let new_due = flag_value(args, "--due");

    if new_title.is_none() && new_desc.is_none() && new_due.is_none() {
        bail!("cards --edit requires at least one of: --title, --description, --due");
    }

    // Validate the due date before any mutation.
    let due_change = new_due.map(parse_due).transpose()?;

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
