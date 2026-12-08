//! Board Editor — aggregate root for one Loaded Board.
//!
//! See `docs/adr/0001-board-editor-aggregate.md`. Owns the in-memory board
//! state; mutations enter via `apply(Command)` which mutates, appends the
//! History Entry, and stages writes for `commit_pending`. Selection State
//! is mutated only through the selection verbs below (ADR-0002).

use std::cell::Cell;
use std::collections::HashMap;

use crate::app::LoadedBoard;
use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::id::{BoardId, CardId};
use crate::model::list::{CardList, build_lists};
use crate::storage::{self, board_store, card_store};
use repair::repair_references;

mod accessors;
mod apply;
mod helpers;
mod invariants;
mod moves;
mod repair;
mod selection;
#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum BoardEditorError {
    #[error("not found: {kind} {id}")]
    NotFound { kind: &'static str, id: String },
    #[error("invariant violated: {0}")]
    Invariant(&'static str),
    #[error(transparent)]
    Storage(#[from] storage::StorageError),
}

impl BoardEditorError {
    fn not_found(kind: &'static str, id: &impl std::fmt::Display) -> Self {
        Self::NotFound {
            kind,
            id: id.to_string(),
        }
    }
}

pub struct BoardEditor {
    board: LoadedBoard,
    last_added_card_id: Option<CardId>,
    /// Non-fatal issues found and auto-repaired while loading the board (orphan
    /// cards reattached, dangling label refs stripped). Surfaced to the user as
    /// a status message; empty on a clean load.
    pub diagnostics: Vec<String>,
}

/// A write staged by `apply`, run by `commit_pending` once the command has
/// fully succeeded.
enum PendingWrite {
    Card(Box<Card>),
    Board,
}

impl PendingWrite {
    /// Stage a snapshot of `card` as it is now.
    fn card(card: &Card) -> Self {
        Self::Card(Box::new(card.clone()))
    }
}

/// A board view with the first Card of the first List selected and nothing
/// scrolled — one selection and scroll slot per active List.
fn fresh_board(meta: BoardMeta, lists: Vec<CardList>, cards: HashMap<CardId, Card>) -> LoadedBoard {
    let num_lists = lists.len();
    LoadedBoard {
        meta,
        lists,
        cards,
        selected_list: 0,
        selected_card: vec![0; num_lists],
        scroll_offset: (0..num_lists).map(|_| Cell::new(0)).collect(),
        label_filter: None,
        detail_item_idx: 0,
        detail_scroll: 0,
        detail_max_scroll: Cell::new(0),
    }
}

impl BoardEditor {
    pub fn load(board_id: &BoardId) -> Result<Self, BoardEditorError> {
        let meta = board_store::load_board(board_id)?;
        let mut cards = card_store::load_all_cards(board_id)?;
        let diagnostics = repair_references(board_id, &meta, &mut cards);
        let lists = build_lists(&meta, &cards, false);
        let editor = Self {
            board: fresh_board(meta, lists, cards),
            last_added_card_id: None,
            diagnostics,
        };
        #[cfg(debug_assertions)]
        if let Err(e) = editor.check_invariants() {
            panic!("board invariant violated after load+repair: {e}");
        }
        Ok(editor)
    }

    /// Test-only constructor for in-memory fixtures (no disk).
    #[cfg(test)]
    pub fn from_loaded(board: LoadedBoard) -> Self {
        Self {
            board,
            last_added_card_id: None,
            diagnostics: Vec::new(),
        }
    }

    pub fn board(&self) -> &LoadedBoard {
        &self.board
    }

    /// Test-only escape hatch for fixtures that need to pre-arrange state.
    #[cfg(test)]
    pub fn board_mut(&mut self) -> &mut LoadedBoard {
        &mut self.board
    }

    /// Re-read the board from disk, preserving Selection State. Membership is
    /// rebuilt from each Card's `list_id`/`position`, so a partially-written
    /// card cannot orphan data here. An error means the board file is gone.
    pub fn reload(&mut self) -> Result<(), BoardEditorError> {
        let meta = board_store::load_board(&self.board.meta.id)?;
        let cards = card_store::load_all_cards(&self.board.meta.id)?;
        let lists = build_lists(&meta, &cards, false);

        // Selection and scroll are kept per List slot; slots of Lists that
        // appeared since start out at the top.
        let num_lists = lists.len();
        let board = &mut self.board;
        board.selected_card = (0..num_lists)
            .map(|i| board.selected_card.get(i).copied().unwrap_or(0))
            .collect();
        board.scroll_offset = (0..num_lists)
            .map(|i| Cell::new(board.scroll_offset.get(i).map_or(0, Cell::get)))
            .collect();
        board.selected_list = board.selected_list.min(num_lists.saturating_sub(1));
        board.meta = meta;
        board.lists = lists;
        board.cards = cards;
        self.drop_dead_label_filter();
        self.board.clamp_selection();
        Ok(())
    }
}
