use super::*;
use crate::model::id::{CardId, ListId};
use crate::model::list::CardList;
use crate::storage::{board_store, card_store};

impl BoardEditor {
    /// Archived Lists of this board, built from the board's `ListMeta`s and the
    /// in-memory Card map (Cards keep their `list_id` when their List is archived).
    pub fn archived_lists(&self) -> Vec<CardList> {
        build_lists(&self.board.meta, &self.board.cards, true)
    }

    /// Permanently delete an archived Card's file. The only hard delete on
    /// Cards — everything else is Archive.
    pub fn delete_archived_card(&mut self, card_id: &CardId) -> Result<(), BoardEditorError> {
        card_store::delete_card(&self.board.meta.id, card_id)?;
        self.board.cards.remove(card_id);
        // Archived cards keep their list membership (ADR-0006).
        for list in &mut self.board.lists {
            list.card_ids.retain(|id| id != card_id);
        }
        Ok(())
    }

    /// Permanently delete an archived List along with its Cards: removes the
    /// Card files and the `ListMeta`, then persists the board. If a Card file
    /// cannot be deleted, the List stays: without it the file would come back
    /// on the next load, reattached to the first List.
    pub fn delete_archived_list(&mut self, list_id: &ListId) -> Result<(), BoardEditorError> {
        let list = self
            .archived_lists()
            .into_iter()
            .find(|l| &l.id == list_id)
            .ok_or_else(|| BoardEditorError::not_found("archived list", list_id))?;
        for cid in &list.card_ids {
            card_store::delete_card(&self.board.meta.id, cid)?;
            self.board.cards.remove(cid);
        }
        // Dropped in memory only once the disk has it dropped too.
        let mut meta = self.board.meta.clone();
        meta.lists.retain(|l| &l.id != list_id);
        board_store::save_board(&meta)?;
        self.board.meta = meta;
        Ok(())
    }

    /// Most recently added card id, set by `Command::AddCard`. Cleared at the
    /// start of every `apply()` call so callers see only this run's result.
    pub fn last_added_card_id(&self) -> Option<&CardId> {
        self.last_added_card_id.as_ref()
    }
}
