//! Identifier resolution for CLI args.
//!
//! Names are matched case-insensitively as a substring. When `--by-id` is
//! present in the command, identifier args are matched as exact IDs
//! instead. Multiple name matches produce an error listing all candidates
//! so the user can re-run with `--by-id` and the unambiguous ID.

use std::collections::HashMap;

use anyhow::bail;

use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::id::{BoardId, CardId};
use crate::model::label::Label;
use crate::model::list::CardList;
use crate::storage::{board_store, card_store};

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
        board_store::list_boards()?,
        partial,
        by_id,
        |b| &b.id,
        |b| &b.name,
        "active board",
    )
}

pub(super) fn find_archived_board(partial: &str, by_id: bool) -> anyhow::Result<BoardMeta> {
    resolve_one_owned(
        board_store::list_archived_boards()?,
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

pub(super) fn find_card_in_lists(
    lists: &[CardList],
    all_cards: &HashMap<CardId, Card>,
    partial: &str,
    include_archived: bool,
    by_id: bool,
) -> anyhow::Result<(CardList, Card)> {
    let mut candidates = lists.iter().flat_map(|list| {
        list.card_ids
            .iter()
            .filter_map(|id| all_cards.get(id))
            .filter(|card| include_archived || !card.archived)
            .map(move |card| (list, card))
    });
    let (list, card) = if by_id {
        candidates
            .find(|(_, card)| card.id == partial)
            .ok_or_else(|| anyhow::anyhow!("No card with ID '{partial}'."))?
    } else {
        let q = name_query(partial);
        let matches: Vec<_> = candidates
            .filter(|(_, card)| card.title.to_lowercase().contains(&q))
            .collect();
        single_match(matches, partial, "card", |(_, c)| {
            format!("{} [{}]", c.title, c.id)
        })?
    };
    Ok((list.clone(), card.clone()))
}

pub(super) fn find_archived_card(
    board_id: &BoardId,
    partial: &str,
    by_id: bool,
) -> anyhow::Result<Card> {
    resolve_one_owned(
        card_store::list_archived_cards(board_id)?,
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
