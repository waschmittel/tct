use super::*;
use crate::command::MoveDir;
use crate::model::id::{CardId, ListId};
use crate::model::rank;

impl BoardEditor {
    /// Moves operate over the *visible* sequence (archived Cards are hidden,
    /// see ADR-0006 / `visible_cards`), so a move past an interleaved archived
    /// Card still shifts the Card one slot in the user-visible order. Only the
    /// moved Card's `position` (and, cross-list, `list_id`) changes; affected
    /// lists' derived `card_ids` are rebuilt from positions. One Card written;
    /// a move past the edge of the board is a no-op.
    pub(super) fn move_card(
        &mut self,
        card_id: &CardId,
        direction: MoveDir,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let (list_idx, raw_idx) = self.locate_card(card_id)?;
        let moved = match direction {
            MoveDir::Up => self.move_card_within_list(card_id, list_idx, raw_idx, true),
            MoveDir::Down => self.move_card_within_list(card_id, list_idx, raw_idx, false),
            MoveDir::Left | MoveDir::Right => match self.neighbour_list(list_idx, direction) {
                Some(dst_idx) => {
                    self.move_card_to_list(card_id, list_idx, raw_idx, dst_idx);
                    true
                }
                None => false,
            },
        };
        if moved {
            pending.push(PendingWrite::card(&self.board.cards[card_id]));
        }
        Ok(())
    }

    /// The active List holding `card_id` and the Card's raw `card_ids` index.
    fn locate_card(&self, card_id: &CardId) -> Result<(usize, usize), BoardEditorError> {
        self.board
            .lists
            .iter()
            .enumerate()
            .find_map(|(list_idx, list)| {
                let raw_idx = list.card_ids.iter().position(|id| id == card_id)?;
                Some((list_idx, raw_idx))
            })
            .ok_or_else(|| BoardEditorError::not_found("card", card_id))
    }

    /// The List left or right of `list_idx`; `None` at the board's edge and
    /// for Up/Down.
    fn neighbour_list(&self, list_idx: usize, direction: MoveDir) -> Option<usize> {
        match direction {
            MoveDir::Left => list_idx.checked_sub(1),
            MoveDir::Right => (list_idx + 1 < self.board.lists.len()).then_some(list_idx + 1),
            MoveDir::Up | MoveDir::Down => None,
        }
    }

    /// Swap the Card with its visible neighbour above (`upwards`) or below by
    /// ranking it between that neighbour and the one beyond. `false` when it
    /// already is the first/last visible Card.
    fn move_card_within_list(
        &mut self,
        card_id: &CardId,
        list_idx: usize,
        raw_idx: usize,
        upwards: bool,
    ) -> bool {
        let visible = self.board.visible_cards(list_idx, None);
        let Some(slot) = visible.iter().position(|&raw| raw == raw_idx) else {
            return false;
        };
        let rank_at = |slot: usize| {
            visible
                .get(slot)
                .and_then(|&raw| self.pos_of_raw(list_idx, raw))
        };
        let (prev, next) = if upwards {
            if slot == 0 {
                return false;
            }
            (slot.checked_sub(2).and_then(rank_at), rank_at(slot - 1))
        } else {
            if slot + 1 >= visible.len() {
                return false;
            }
            (rank_at(slot + 1), rank_at(slot + 2))
        };
        let position = rank::between(prev, next);

        if let Some(card) = self.board.cards.get_mut(card_id) {
            card.position = position;
        }
        self.rebuild_list(list_idx);
        self.select_moved_card(list_idx, card_id);
        true
    }

    /// Move the Card into List `dst_idx`, landing at the same visible slot
    /// (clamped to the destination's visible length), between that slot's
    /// visible neighbours.
    fn move_card_to_list(
        &mut self,
        card_id: &CardId,
        src_idx: usize,
        raw_idx: usize,
        dst_idx: usize,
    ) {
        let slot = self
            .board
            .visible_cards(src_idx, None)
            .iter()
            .position(|&raw| raw == raw_idx)
            .unwrap_or(0);
        let dst_visible = self.board.visible_cards(dst_idx, None);
        let insert_at = slot.min(dst_visible.len());
        let rank_at = |slot: usize| {
            dst_visible
                .get(slot)
                .and_then(|&raw| self.pos_of_raw(dst_idx, raw))
        };
        let position = rank::between(
            insert_at.checked_sub(1).and_then(rank_at),
            rank_at(insert_at),
        );

        let dst_list_id = self.board.lists[dst_idx].id.clone();
        if let Some(card) = self.board.cards.get_mut(card_id) {
            card.list_id = dst_list_id;
            card.position = position;
        }
        self.rebuild_list(src_idx);
        self.rebuild_list(dst_idx);
        self.board.selected_list = dst_idx;
        self.select_moved_card(dst_idx, card_id);
    }

    /// Selection follows a moved Card to its new slot.
    fn select_moved_card(&mut self, list_idx: usize, card_id: &CardId) {
        if let Some(ordinal) = self.visible_ordinal(list_idx, card_id)
            && let Some(slot) = self.board.selected_card.get_mut(list_idx)
        {
            *slot = ordinal;
        }
    }

    pub(super) fn move_list(
        &mut self,
        list_id: &ListId,
        direction: MoveDir,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let i = self.list_idx(list_id)?;
        if matches!(direction, MoveDir::Up | MoveDir::Down) {
            return Err(BoardEditorError::Invariant("MoveList only Left/Right"));
        }
        let Some(target) = self.neighbour_list(i, direction) else {
            return Ok(());
        };
        // Reflect the active-view swap in meta.lists by swapping the two list
        // ids there (archived entries may sit between them, so use their actual
        // positions in meta.lists).
        let meta_idx = |idx: usize| {
            let id = &self.board.lists[idx].id;
            self.board.meta.lists.iter().position(|l| l.id == *id)
        };
        if let (Some(mi), Some(mt)) = (meta_idx(i), meta_idx(target)) {
            self.board.meta.lists.swap(mi, mt);
        }
        self.board.lists.swap(i, target);
        self.board.selected_card.swap(i, target);
        self.board.scroll_offset.swap(i, target);
        if self.board.selected_list == i {
            self.board.selected_list = target;
        } else if self.board.selected_list == target {
            self.board.selected_list = i;
        }
        pending.push(PendingWrite::Board);
        Ok(())
    }
}
