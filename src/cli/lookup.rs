//! Identifier resolution for CLI args.
//!
//! Names are matched case-insensitively as a substring. When `--by-id` is
//! present in the command, identifier args are matched as exact IDs
//! instead. Multiple name matches produce an error listing all candidates
//! so the user can re-run with `--by-id` and the unambiguous ID.
//!
//! A Board is resolved from the [`board_directory`] listing and then loaded
//! once ([`open_board`]); Lists, Cards and Labels are resolved in that one
//! loaded board.

use anyhow::bail;

use super::util::{active_cards, archived_cards};
use crate::app::LoadedBoard;
use crate::board_directory;
use crate::board_editor::BoardEditor;
use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::label::Label;
use crate::model::list::CardList;

/// Find one item from a borrowed slice by exact ID or by case-insensitive name substring.
pub(super) fn resolve_one_ref<'a, T>(
    items: &'a [T],
    partial: &str,
    by_id: bool,
    id_of: impl Fn(&T) -> &str,
    name_of: impl Fn(&T) -> &str,
    entity: &str,
) -> anyhow::Result<&'a T> {
    let idx = resolve_index(items, partial, by_id, id_of, name_of, entity)?;
    Ok(&items[idx])
}

/// Find one item from an owned Vec by exact ID or by case-insensitive name substring.
pub(super) fn resolve_one_owned<T>(
    mut items: Vec<T>,
    partial: &str,
    by_id: bool,
    id_of: impl Fn(&T) -> &str,
    name_of: impl Fn(&T) -> &str,
    entity: &str,
) -> anyhow::Result<T> {
    let idx = resolve_index(&items, partial, by_id, id_of, name_of, entity)?;
    Ok(items.swap_remove(idx))
}

fn resolve_index<T>(
    items: &[T],
    partial: &str,
    by_id: bool,
    id_of: impl Fn(&T) -> &str,
    name_of: impl Fn(&T) -> &str,
    entity: &str,
) -> anyhow::Result<usize> {
    if by_id {
        return items
            .iter()
            .position(|x| id_of(x) == partial)
            .ok_or_else(|| anyhow::anyhow!("No {entity} with ID '{partial}'."));
    }
    let q = name_query(partial);
    let matches: Vec<(usize, &T)> = items
        .iter()
        .enumerate()
        .filter(|(_, x)| name_of(x).to_lowercase().contains(&q))
        .collect();
    let (idx, _) = single_match(matches, partial, entity, |(_, x)| {
        format!("{} [{}]", name_of(x), id_of(x))
    })?;
    Ok(idx)
}

/// The one name match, or the error for none or several (listing them).
fn single_match<T>(
    matches: Vec<T>,
    partial: &str,
    entity: &str,
    describe: impl Fn(&T) -> String,
) -> anyhow::Result<T> {
    if matches.len() > 1 {
        let descs: Vec<_> = matches.iter().map(describe).collect();
        bail!(
            "Multiple {entity}s match '{partial}': {}.",
            descs.join(", ")
        );
    }
    matches
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("No {entity} matches '{partial}'."))
}

pub(super) fn find_board(partial: &str, by_id: bool) -> anyhow::Result<BoardMeta> {
    resolve_one_owned(
        board_directory::list()?,
        partial,
        by_id,
        |b| &b.id,
        |b| &b.name,
        "active board",
    )
}

/// The active Board `partial` names, loaded for the whole command: reads go
/// through [`BoardEditor::board`], changes through [`BoardEditor::apply`].
pub(super) fn open_board(partial: &str, by_id: bool) -> anyhow::Result<BoardEditor> {
    Ok(BoardEditor::from_meta(find_board(partial, by_id)?)?)
}

pub(super) fn find_archived_board(partial: &str, by_id: bool) -> anyhow::Result<BoardMeta> {
    resolve_one_owned(
        board_directory::list_archived()?,
        partial,
        by_id,
        |b| &b.id,
        |b| &b.name,
        "archived board",
    )
}

pub(super) fn find_list<'a>(
    lists: &'a [CardList],
    partial: &str,
    by_id: bool,
) -> anyhow::Result<&'a CardList> {
    resolve_one_ref(lists, partial, by_id, |l| &l.id, |l| &l.name, "list")
}

/// The active Card `partial` names in an active List of `board`, with that List.
pub(super) fn find_card<'a>(
    board: &'a LoadedBoard,
    partial: &str,
    by_id: bool,
) -> anyhow::Result<(&'a CardList, &'a Card)> {
    let mut candidates = board.lists.iter().flat_map(|list| {
        active_cards(&list.card_ids, &board.cards)
            .into_iter()
            .map(move |card| (list, card))
    });
    if by_id {
        return candidates
            .find(|(_, card)| card.id == partial)
            .ok_or_else(|| anyhow::anyhow!("No card with ID '{partial}'."));
    }
    let q = name_query(partial);
    let matches: Vec<_> = candidates
        .filter(|(_, card)| card.title.to_lowercase().contains(&q))
        .collect();
    single_match(matches, partial, "card", |(_, c)| {
        format!("{} [{}]", c.title, c.id)
    })
}

pub(super) fn find_archived_card<'a>(
    board: &'a LoadedBoard,
    partial: &str,
    by_id: bool,
) -> anyhow::Result<&'a Card> {
    resolve_one_owned(
        archived_cards(board),
        partial,
        by_id,
        |c| &c.id,
        |c| &c.title,
        "archived card",
    )
}

pub(super) fn find_label<'a>(
    labels: &'a [Label],
    partial: &str,
    by_id: bool,
) -> anyhow::Result<&'a Label> {
    resolve_one_ref(labels, partial, by_id, |l| &l.id, |l| &l.name, "label")
}

/// A name query as names are stored (tabs expanded), lowercased for matching.
pub(super) fn name_query(partial: &str) -> String {
    crate::tabs::expand(partial).to_lowercase()
}
