//! Argument-parsing primitives and shared formatting helpers used across
//! CLI subcommands. The arg helpers expect already-split positional args
//! (the leading subcommand is stripped in [`super::run`]).

use std::collections::HashMap;

use chrono::Utc;

use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::id::{BoardId, CardId};
use crate::model::label::{Label, LabelColor};
use crate::model::list::CardList;
use crate::storage::{board_store, card_store};
use crate::{errln, outln};

// ── Argument parsing ──────────────────────────────────────────────────────────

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
    // Reload through load_board so a legacy board is migrated (and its `lists`
    // populated) before we derive membership — CLI reads can hit boards the TUI
    // has never opened.
    let fresh = board_store::load_board(&meta.id).unwrap_or_else(|_| meta.clone());
    let cards = card_store::load_all_cards(&meta.id).unwrap_or_else(|e| {
        errln!("Error: {e}");
        std::process::exit(1);
    });
    let lists = crate::model::list::build_lists(&fresh, &cards, false);
    (lists, cards)
}

pub(super) fn count_active(card_ids: &[CardId], cards: &HashMap<CardId, Card>) -> usize {
    card_ids
        .iter()
        .filter(|id| cards.get(*id).map(|c| !c.archived).unwrap_or(false))
        .count()
}

pub(super) fn board_summary_counts(board_id: &BoardId) -> (usize, usize) {
    let meta = match board_store::load_board(board_id) {
        Ok(m) => m,
        Err(_) => return (0, 0),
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
    let label_names: Vec<_> = card
        .resolved_labels(labels)
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    let label_str = if label_names.is_empty() {
        String::new()
    } else {
        format!("  [{}]", label_names.join(", "))
    };
    let due_str = match card.due_date {
        None => String::new(),
        Some(d) => {
            let today = Utc::now().date_naive();
            if d < today {
                format!("  due: {d} (OVERDUE)")
            } else {
                format!("  due: {d}")
            }
        }
    };
    let checklist_str = match card.checklist_progress() {
        None => String::new(),
        Some((done, total)) => format!("  checklist: {done}/{total}"),
    };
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

    let label_names: Vec<_> = card
        .resolved_labels(&board.labels)
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    if !label_names.is_empty() {
        outln!("Labels:      {}", label_names.join(", "));
    }

    if let Some(d) = card.due_date {
        let today = Utc::now().date_naive();
        if d < today {
            outln!("Due:         {d} (OVERDUE)");
        } else {
            outln!("Due:         {d}");
        }
    }

    if let Some((done, total)) = card.checklist_progress() {
        outln!("Checklist:   {done}/{total}");
        for item in &card.checklist {
            let mark = if item.completed { "x" } else { " " };
            outln!("  [{}] {}", mark, item.text);
        }
    }

    outln!("Created:     {}", card.created_at.format("%Y-%m-%d"));
    outln!("Updated:     {}", card.updated_at.format("%Y-%m-%d"));

    if !card.description.is_empty() {
        outln!("Description:");
        // Tabs as the editor, read view and PDF show them (`crate::tabs`).
        for line in crate::tabs::expand(&card.description).lines() {
            outln!("  {line}");
        }
    }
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
