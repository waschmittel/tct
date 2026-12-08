//! Argument-parsing primitives and shared formatting helpers used across
//! CLI subcommands. The arg helpers expect already-split positional args
//! (the leading subcommand is stripped in [`super::run`]).

use std::collections::HashMap;

use chrono::{NaiveDate, Utc};

use crate::model::board::BoardMeta;
use crate::model::card::{Card, ChecklistItem};
use crate::model::id::{BoardId, CardId};
use crate::model::label::{Label, LabelColor};
use crate::model::list::CardList;
use crate::storage::{board_store, card_store};
use crate::{errln, outln};

// ── Argument parsing ──────────────────────────────────────────────────────────

/// The positional argument at `idx`, or `missing` as the error.
pub(super) fn required_arg<'a>(
    args: &'a [String],
    idx: usize,
    missing: &str,
) -> anyhow::Result<&'a str> {
    args.get(idx)
        .map(String::as_str)
        .ok_or_else(|| anyhow::anyhow!("{missing}"))
}

pub(super) fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

pub(super) fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

pub(super) fn flag_values2<'a>(args: &'a [String], flag: &str) -> Option<(&'a str, &'a str)> {
    args.windows(3)
        .find(|w| w[0] == flag)
        .map(|w| (w[1].as_str(), w[2].as_str()))
}

pub(super) fn flag_values_all<'a>(args: &'a [String], flag: &str) -> Vec<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].as_str())
        .collect()
}

// ── Data loading ──────────────────────────────────────────────────────────────

/// Load a board's full Card map and its active (non-archived) Lists, with each
/// List's `card_ids` derived from the Cards' `list_id`/`position`.
pub(super) fn lists_and_cards(meta: &BoardMeta) -> (Vec<CardList>, HashMap<CardId, Card>) {
    let cards = card_store::load_all_cards(&meta.id).unwrap_or_else(|e| {
        errln!("Error: {e}");
        std::process::exit(1);
    });
    let lists = crate::model::list::build_lists(meta, &cards, false);
    (lists, cards)
}

/// The non-archived Cards among `card_ids`, in order.
pub(super) fn active_cards<'a>(
    card_ids: &[CardId],
    cards: &'a HashMap<CardId, Card>,
) -> Vec<&'a Card> {
    card_ids
        .iter()
        .filter_map(|id| cards.get(id))
        .filter(|c| !c.archived)
        .collect()
}

pub(super) fn count_active(card_ids: &[CardId], cards: &HashMap<CardId, Card>) -> usize {
    active_cards(card_ids, cards).len()
}

/// `(lists, active cards)` of a board; `(0, 0)` when it cannot be read.
pub(super) fn board_summary_counts(board_id: &BoardId) -> (usize, usize) {
    let Ok(meta) = board_store::load_board(board_id) else {
        return (0, 0);
    };
    let (lists, cards) = lists_and_cards(&meta);
    let total = lists
        .iter()
        .map(|l| count_active(&l.card_ids, &cards))
        .sum();
    (lists.len(), total)
}

// ── Output formatting ─────────────────────────────────────────────────────────

pub(super) fn print_card_line(idx: usize, card: &Card, labels: &[Label]) {
    let names = label_names(card, labels);
    let label_str = if names.is_empty() {
        String::new()
    } else {
        format!("  [{}]", names.join(", "))
    };
    let due_str = card
        .due_date
        .map_or_else(String::new, |d| format!("  due: {}", due_text(d)));
    let checklist_str = card
        .checklist_progress()
        .map_or_else(String::new, |(done, total)| {
            format!("  checklist: {done}/{total}")
        });
    outln!(
        "    {idx}. [{}]  {}{label_str}{due_str}{checklist_str}",
        card.id,
        card.title
    );
}

pub(super) fn print_card_detail(card: &Card, board: &BoardMeta, list: &CardList) {
    outln!("Card:        {} [{}]", card.title, card.id);
    outln!("Board:       {} [{}]", board.name, board.id);
    outln!("List:        {} [{}]", list.name, list.id);

    let names = label_names(card, &board.labels);
    if !names.is_empty() {
        outln!("Labels:      {}", names.join(", "));
    }

    if let Some(d) = card.due_date {
        outln!("Due:         {}", due_text(d));
    }

    if let Some((done, total)) = card.checklist_progress() {
        outln!("Checklist:   {done}/{total}");
        for item in &card.checklist {
            outln!("  [{}] {}", check_mark(item), item.text);
        }
    }

    outln!("Created:     {}", card.created_at.format("%Y-%m-%d"));
    outln!("Updated:     {}", card.updated_at.format("%Y-%m-%d"));

    if !card.description.is_empty() {
        outln!("Description:");
        // Tabs as the editor, read view and PDF show them.
        for line in crate::tabs::expand(&card.description).lines() {
            outln!("  {line}");
        }
    }
}

fn label_names<'a>(card: &Card, labels: &'a [Label]) -> Vec<&'a str> {
    card.resolved_labels(labels)
        .into_iter()
        .map(|l| l.name.as_str())
        .collect()
}

/// The due date, flagged when it is in the past.
fn due_text(due: NaiveDate) -> String {
    if due < Utc::now().date_naive() {
        format!("{due} (OVERDUE)")
    } else {
        due.to_string()
    }
}

/// The checkbox filling of a checklist item: `x` when done.
pub(super) fn check_mark(item: &ChecklistItem) -> &'static str {
    if item.completed { "x" } else { " " }
}

pub(super) fn fmt_progress(card: &Card) -> String {
    match card.checklist_progress() {
        None => "no items".to_string(),
        Some((done, total)) => format!("{done}/{total}"),
    }
}

pub(super) fn label_color_name(color: &LabelColor) -> &'static str {
    match color {
        LabelColor::Red => "red",
        LabelColor::Orange => "orange",
        LabelColor::Yellow => "yellow",
        LabelColor::Green => "green",
        LabelColor::Blue => "blue",
        LabelColor::Purple => "purple",
        LabelColor::Pink => "pink",
        LabelColor::Cyan => "cyan",
        LabelColor::Custom { .. } => "custom",
    }
}
