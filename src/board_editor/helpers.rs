use super::*;
use crate::model::board::ListMeta;
use crate::model::card::{Card, HistoryField};
use crate::model::id::{CardId, LabelId, ListId};
use crate::model::label::Label;
use crate::model::list::ordered_card_ids;
use crate::model::rank;
use crate::storage::{board_store, card_store};

impl BoardEditor {
    /// Ranks of the Cards currently in `list_id`, archived ones included.
    fn positions_in<'a>(&'a self, list_id: &'a ListId) -> impl Iterator<Item = f64> + 'a {
        self.board
            .cards
            .values()
            .filter(move |c| c.list_id == *list_id)
            .map(|c| c.position)
    }

    /// Fractional rank one past the last Card currently in `list_id`.
    pub(super) fn next_position(&self, list_id: &ListId) -> f64 {
        rank::after_last(self.positions_in(list_id))
    }

    /// Fractional rank one before the first Card currently in `list_id`.
    pub(super) fn first_position(&self, list_id: &ListId) -> f64 {
        rank::before_first(self.positions_in(list_id))
    }

    /// `position` of the Card at raw `card_ids` index `idx` in list `list_idx`.
    pub(super) fn pos_of_raw(&self, list_idx: usize, idx: usize) -> Option<f64> {
        self.board.lists[list_idx]
            .card_ids
            .get(idx)
            .and_then(|id| self.board.cards.get(id))
            .map(|c| c.position)
    }

    /// Ordinal of `card_id` within list `list_idx`'s visible (non-archived)
    /// sequence — the index space of `selected_card`.
    pub(super) fn visible_ordinal(&self, list_idx: usize, card_id: &CardId) -> Option<usize> {
        let card_ids = &self.board.lists[list_idx].card_ids;
        self.board
            .visible_cards(list_idx, None)
            .into_iter()
            .position(|raw| card_ids[raw] == *card_id)
    }

    /// Re-derive a list's in-memory `card_ids` from the current Card positions,
    /// so the live view matches what a reload would produce.
    pub(super) fn rebuild_list(&mut self, list_idx: usize) {
        let list = &mut self.board.lists[list_idx];
        list.card_ids = ordered_card_ids(&list.id, &self.board.cards);
    }

    pub(super) fn card_mut(&mut self, card_id: &CardId) -> Result<&mut Card, BoardEditorError> {
        self.board
            .cards
            .get_mut(card_id)
            .ok_or_else(|| BoardEditorError::not_found("card", card_id))
    }

    /// Index of `list_id` among the active Lists.
    pub(super) fn list_idx(&self, list_id: &ListId) -> Result<usize, BoardEditorError> {
        self.board
            .lists
            .iter()
            .position(|l| l.id == *list_id)
            .ok_or_else(|| BoardEditorError::not_found("list", list_id))
    }

    /// The persisted definition of `list_id`, active or archived.
    pub(super) fn list_meta_mut(
        &mut self,
        list_id: &ListId,
    ) -> Result<&mut ListMeta, BoardEditorError> {
        self.board
            .meta
            .lists
            .iter_mut()
            .find(|l| l.id == *list_id)
            .ok_or_else(|| BoardEditorError::not_found("list", list_id))
    }

    /// Index of `label_id` in the board's labels.
    pub(super) fn label_idx(&self, label_id: &LabelId) -> Result<usize, BoardEditorError> {
        self.board
            .meta
            .labels
            .iter()
            .position(|l| l.id == *label_id)
            .ok_or_else(|| BoardEditorError::not_found("label", label_id))
    }

    pub(super) fn label_mut(&mut self, label_id: &LabelId) -> Result<&mut Label, BoardEditorError> {
        let idx = self.label_idx(label_id)?;
        Ok(&mut self.board.meta.labels[idx])
    }

    /// Board commands name their board; only the loaded one can be changed.
    pub(super) fn ensure_loaded_board(&self, board_id: &BoardId) -> Result<(), BoardEditorError> {
        if *board_id == self.board.meta.id {
            Ok(())
        } else {
            Err(BoardEditorError::not_found("board", board_id))
        }
    }

    /// Merges label `from` into `into`: every card carrying `from` gets `into`
    /// instead (once), then `from` is removed from the board.
    pub(super) fn merge_label(
        &mut self,
        from: &LabelId,
        into: &LabelId,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let from_idx = self.label_idx(from)?;
        let from_name = self.board.meta.labels.remove(from_idx).name;
        let labels = &self.board.meta.labels;
        let into_name = labels
            .iter()
            .find(|l| l.id == *into)
            .map_or_else(String::new, |l| l.name.clone());
        for card in self.board.cards.values_mut() {
            let Some(pos) = card.label_ids.iter().position(|id| id == from) else {
                continue;
            };
            let old = card.label_names_text(labels);
            if card.label_ids.contains(into) {
                card.label_ids.remove(pos);
            } else {
                card.label_ids[pos] = into.clone();
            }
            let new = card.label_names_text(labels);
            card.log_change(
                HistoryField::Labels,
                format!("Merged label '{from_name}' into '{into_name}'"),
                Some(old),
                Some(new),
            );
            pending.push(PendingWrite::card(card));
        }
        if self.board.label_filter.as_ref() == Some(from) {
            self.board.label_filter = Some(into.clone());
        }
        pending.push(PendingWrite::Board);
        Ok(())
    }

    /// Clears the label filter when its label no longer exists — deleted
    /// here or by a remote change picked up on reload — so it cannot hide
    /// every card.
    pub(super) fn drop_dead_label_filter(&mut self) {
        if let Some(id) = &self.board.label_filter
            && !self.board.meta.labels.iter().any(|l| l.id == *id)
        {
            self.board.label_filter = None;
        }
    }

    pub(super) fn commit_pending(&self, writes: Vec<PendingWrite>) -> Result<(), BoardEditorError> {
        for write in writes {
            match write {
                PendingWrite::Card(mut card) => {
                    // Lazy label cleanup: drop label_ids that no longer name a
                    // board label, so a card sheds dead refs on its next save.
                    card.label_ids
                        .retain(|id| self.board.meta.labels.iter().any(|l| &l.id == id));
                    card_store::save_card(&self.board.meta.id, &card)?
                }
                PendingWrite::Board => board_store::save_board(&self.board.meta)?,
            }
        }
        Ok(())
    }
}
