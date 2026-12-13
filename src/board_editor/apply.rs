use super::*;
use crate::command::Command;
use crate::model::board::{ListMeta, NewCardPosition};
use crate::model::card::{Card, ChecklistItem, HistoryField};
use crate::model::id::{CardId, LabelId, ListId};
use crate::model::label::Label;
use crate::model::list::ordered_card_ids;
use crate::tabs;

const CHECKLIST_OUT_OF_RANGE: &str = "checklist index out of range";

impl BoardEditor {
    /// Apply one domain mutation: change the in-memory board, record history,
    /// then persist what changed.
    ///
    /// A failed command leaves the board as the disk has it (ADR-0031): one
    /// that fails before writing is rolled back; after a failed write the
    /// board is re-read, since an earlier write of the same command may have
    /// landed — and rolled back if it cannot be read.
    pub fn apply(&mut self, cmd: Command) -> Result<(), BoardEditorError> {
        self.last_added_card_id = None;
        let before = self.board.clone();
        let committed = self.stage(cmd).map(|pending| self.commit_pending(pending));
        match committed {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                self.roll_back(before);
                // Unreadable: the rolled-back board is the best account left.
                let _ = self.reload();
                return Err(e);
            }
            Err(e) => {
                self.roll_back(before);
                return Err(e);
            }
        }
        self.board.clamp_selection();
        #[cfg(debug_assertions)]
        if let Err(e) = self.check_invariants() {
            panic!("board invariant violated after applying command: {e}");
        }
        Ok(())
    }

    fn roll_back(&mut self, before: LoadedBoard) {
        self.board = before;
        self.last_added_card_id = None;
    }

    /// Change the in-memory board and say what to write.
    fn stage(&mut self, cmd: Command) -> Result<Vec<PendingWrite>, BoardEditorError> {
        let mut pending: Vec<PendingWrite> = Vec::new();
        match cmd {
            // ── Cards ──────────────────────────────────────────────────────
            Command::ArchiveCard { card_id } => {
                // Membership (`list_id`/`position`) is left intact — only the
                // archived flag changes. visible_cards hides archived cards, and
                // restoring needs no membership reconstruction (no orphan window).
                self.update_card(&card_id, &mut pending, |card| {
                    card.archived = true;
                    card.log("Archived");
                    Ok(())
                })?;
            }
            Command::RestoreCard { card_id } => self.restore_card(&card_id, &mut pending)?,
            Command::EditCardTitle { card_id, title } => {
                let title = tabs::expand(&title);
                self.update_card(&card_id, &mut pending, |card| {
                    if card.title == title {
                        card.touch();
                    } else {
                        let old = std::mem::replace(&mut card.title, title);
                        card.log_change(
                            HistoryField::Title,
                            "Edited title",
                            Some(old),
                            Some(card.title.clone()),
                        );
                    }
                    Ok(())
                })?;
            }
            Command::EditCardDescription {
                card_id,
                body,
                cursor,
            } => {
                self.update_card(&card_id, &mut pending, |card| {
                    if cursor.is_some() {
                        card.description_cursor = cursor;
                    }
                    if card.description == body {
                        card.touch();
                    } else {
                        let old = std::mem::replace(&mut card.description, body);
                        card.log_change(
                            HistoryField::Description,
                            "Edited description",
                            Some(old),
                            Some(card.description.clone()),
                        );
                    }
                    Ok(())
                })?;
            }
            Command::SetDueDate { card_id, date } => {
                self.update_card(&card_id, &mut pending, |card| {
                    let prev = card.due_date.replace(date);
                    if prev == Some(date) {
                        card.touch();
                    } else {
                        card.log_change(
                            HistoryField::DueDate,
                            format!("Set due date to {date}"),
                            prev.map(|d| d.to_string()),
                            Some(date.to_string()),
                        );
                    }
                    Ok(())
                })?;
            }
            Command::ClearDueDate { card_id } => {
                self.update_card(&card_id, &mut pending, |card| {
                    match card.due_date.take() {
                        Some(prev) => card.log_change(
                            HistoryField::DueDate,
                            "Cleared due date",
                            Some(prev.to_string()),
                            None,
                        ),
                        None => card.touch(),
                    }
                    Ok(())
                })?;
            }
            Command::ToggleLabel { card_id, label_id } => {
                self.toggle_label(&card_id, label_id, &mut pending)?;
            }
            Command::DeleteHistoryEntry { card_id, index } => {
                self.update_card(&card_id, &mut pending, |card| {
                    if index >= card.history.len() {
                        return Err(BoardEditorError::Invariant("history index out of range"));
                    }
                    card.history.remove(index);
                    card.touch();
                    Ok(())
                })?;
            }
            Command::AddCard { list_id, title } => self.add_card(list_id, title, &mut pending)?,
            Command::MoveCard { card_id, direction } => {
                self.move_card(&card_id, direction, &mut pending)?;
            }

            // ── Checklist ──────────────────────────────────────────────────
            Command::AddChecklistItem { card_id, text } => {
                let text = tabs::expand(&text);
                let new_idx = self.update_card(&card_id, &mut pending, |card| {
                    let action = format!("Added checklist item '{text}'");
                    let old = card.checklist_as_markdown();
                    card.checklist.push(ChecklistItem {
                        text,
                        completed: false,
                    });
                    card.log_checklist(action, old);
                    Ok(card.checklist.len() - 1)
                })?;
                // Detail cursor follows the new item.
                self.board.detail_item_idx = new_idx;
            }
            Command::EditChecklistItem {
                card_id,
                item_idx,
                text,
            } => {
                let text = tabs::expand(&text);
                self.update_card(&card_id, &mut pending, |card| {
                    let old_checklist = card.checklist_as_markdown();
                    let item = card
                        .checklist
                        .get_mut(item_idx)
                        .ok_or(BoardEditorError::Invariant(CHECKLIST_OUT_OF_RANGE))?;
                    if item.text == text {
                        card.touch();
                    } else {
                        let old_text = std::mem::replace(&mut item.text, text);
                        let action =
                            format!("Renamed checklist item '{old_text}' → '{}'", item.text);
                        card.log_checklist(action, old_checklist);
                    }
                    Ok(())
                })?;
            }
            Command::ToggleChecklistItem { card_id, item_idx } => {
                self.update_card(&card_id, &mut pending, |card| {
                    let old = card.checklist_as_markdown();
                    let item = card
                        .checklist
                        .get_mut(item_idx)
                        .ok_or(BoardEditorError::Invariant(CHECKLIST_OUT_OF_RANGE))?;
                    item.completed = !item.completed;
                    let verb = if item.completed {
                        "Completed"
                    } else {
                        "Uncompleted"
                    };
                    let action = format!("{verb} checklist item '{}'", item.text);
                    card.log_checklist(action, old);
                    Ok(())
                })?;
            }
            Command::RemoveChecklistItem { card_id, item_idx } => {
                let remaining = self.update_card(&card_id, &mut pending, |card| {
                    if item_idx >= card.checklist.len() {
                        return Err(BoardEditorError::Invariant(CHECKLIST_OUT_OF_RANGE));
                    }
                    let old = card.checklist_as_markdown();
                    let removed = card.checklist.remove(item_idx);
                    card.log_checklist(format!("Removed checklist item '{}'", removed.text), old);
                    Ok(card.checklist.len())
                })?;
                // Clamp detail cursor to the shrunk checklist.
                if self.board.detail_item_idx >= remaining && remaining > 0 {
                    self.board.detail_item_idx = remaining - 1;
                }
            }
            Command::ReorderChecklistItem { card_id, from, to } => {
                self.update_card(&card_id, &mut pending, |card| {
                    let len = card.checklist.len();
                    if from >= len || to >= len {
                        return Err(BoardEditorError::Invariant(CHECKLIST_OUT_OF_RANGE));
                    }
                    if from == to {
                        card.touch();
                    } else {
                        let old = card.checklist_as_markdown();
                        let item = card.checklist.remove(from);
                        let action = format!("Reordered checklist item '{}'", item.text);
                        card.checklist.insert(to, item);
                        card.log_checklist(action, old);
                    }
                    Ok(())
                })?;
                // Detail cursor follows the moved item.
                self.board.detail_item_idx = to;
            }

            // ── Lists ──────────────────────────────────────────────────────
            Command::AddList { name } => self.add_list(name, &mut pending),
            Command::ArchiveList { list_id } => self.archive_list(&list_id, &mut pending)?,
            Command::RestoreList { list_id } => self.restore_list(list_id, &mut pending)?,
            Command::RenameList { list_id, name } => {
                let name = tabs::expand(&name);
                self.list_meta_mut(&list_id)?.name = name.clone();
                if let Some(list) = self.board.lists.iter_mut().find(|l| l.id == list_id) {
                    list.name = name;
                }
                pending.push(PendingWrite::Board);
            }
            Command::MoveList { list_id, direction } => {
                self.move_list(&list_id, direction, &mut pending)?;
            }

            // ── Board ──────────────────────────────────────────────────────
            Command::ArchiveBoard { board_id } => {
                self.ensure_loaded_board(&board_id)?;
                self.board.meta.archived = true;
                pending.push(PendingWrite::Board);
            }
            Command::RestoreBoard { board_id } => {
                self.ensure_loaded_board(&board_id)?;
                self.board.meta.archived = false;
                pending.push(PendingWrite::Board);
            }
            Command::RenameBoard { name } => {
                self.board.meta.name = tabs::expand(&name);
                pending.push(PendingWrite::Board);
            }
            Command::SetAccentColor { color } => {
                self.board.meta.accent_color = color;
                pending.push(PendingWrite::Board);
            }
            Command::SetNewCardPosition { position } => {
                self.board.meta.new_card_position = position;
                pending.push(PendingWrite::Board);
            }
            Command::SetShowCreatedDate { show } => {
                self.board.meta.show_created_date = show;
                pending.push(PendingWrite::Board);
            }
            Command::SetShowUpdatedDate { show } => {
                self.board.meta.show_updated_date = show;
                pending.push(PendingWrite::Board);
            }
            Command::SetFocusEditor { on } => {
                self.board.meta.focus_editor = on;
                pending.push(PendingWrite::Board);
            }
            Command::SetTocPinned { pinned } => {
                self.board.meta.toc_pinned = pinned;
                pending.push(PendingWrite::Board);
            }

            // ── Labels ─────────────────────────────────────────────────────
            Command::DefineLabel { name, color } => {
                self.board.meta.labels.push(Label::new(name, color));
                pending.push(PendingWrite::Board);
            }
            Command::RenameLabel { label_id, name } => {
                self.rename_label(&label_id, name, &mut pending)?;
            }
            Command::SetLabelColor { label_id, color } => {
                self.label_mut(&label_id)?.color = color;
                pending.push(PendingWrite::Board);
            }
            Command::DeleteLabel { label_id } => {
                let idx = self.label_idx(&label_id)?;
                self.board.meta.labels.remove(idx);
                // Dead label_ids are NOT scrubbed from every card here. They are
                // harmless in memory (resolved_labels/matches_search ignore
                // unknown ids) and get pruned lazily the next time each card is
                // saved (see commit_pending).
                pending.push(PendingWrite::Board);
            }
            Command::ReorderLabels { from, to } => {
                let len = self.board.meta.labels.len();
                if from >= len || to >= len {
                    return Err(BoardEditorError::Invariant("label index out of range"));
                }
                if from != to {
                    self.board.meta.labels.swap(from, to);
                    pending.push(PendingWrite::Board);
                }
            }
        }
        self.drop_dead_label_filter();
        Ok(pending)
    }

    /// Run `edit` on one Card and, when it succeeds, stage the Card's write.
    fn update_card<T>(
        &mut self,
        card_id: &CardId,
        pending: &mut Vec<PendingWrite>,
        edit: impl FnOnce(&mut Card) -> Result<T, BoardEditorError>,
    ) -> Result<T, BoardEditorError> {
        let card = self.card_mut(card_id)?;
        let result = edit(card)?;
        pending.push(PendingWrite::card(card));
        Ok(result)
    }

    fn restore_card(
        &mut self,
        card_id: &CardId,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        // Reattach to a live List if the card's own list_id is missing or
        // points at a non-active List, so it can never come back orphaned.
        let home = self.card_mut(card_id)?.list_id.clone();
        let new_home = if self.board.lists.iter().any(|l| l.id == home) {
            None
        } else {
            self.board
                .lists
                .first()
                .map(|first| (first.id.clone(), self.next_position(&first.id)))
        };
        let restored_to = self.update_card(card_id, pending, |card| {
            card.archived = false;
            if let Some((list_id, position)) = new_home {
                card.list_id = list_id;
                card.position = position;
            }
            card.log("Restored from archive");
            Ok(card.list_id.clone())
        })?;
        // Reflect membership in the in-memory list ordering.
        if let Some(list) = self.board.lists.iter_mut().find(|l| l.id == restored_to)
            && !list.card_ids.contains(card_id)
        {
            list.card_ids.push(card_id.clone());
        }
        Ok(())
    }

    fn toggle_label(
        &mut self,
        card_id: &CardId,
        label_id: LabelId,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let label_name = self.board.meta.labels[self.label_idx(&label_id)?]
            .name
            .clone();
        // Field-level borrows: the card is changed while the labels are read.
        let board_labels = &self.board.meta.labels;
        let card = self
            .board
            .cards
            .get_mut(card_id)
            .ok_or_else(|| BoardEditorError::not_found("card", card_id))?;
        let old = card.label_names_text(board_labels);
        let action = if let Some(pos) = card.label_ids.iter().position(|id| *id == label_id) {
            card.label_ids.remove(pos);
            format!("Removed label '{label_name}'")
        } else {
            card.label_ids.push(label_id);
            format!("Added label '{label_name}'")
        };
        let new = card.label_names_text(board_labels);
        card.log_change(HistoryField::Labels, action, Some(old), Some(new));
        pending.push(PendingWrite::card(card));
        Ok(())
    }

    fn add_card(
        &mut self,
        list_id: ListId,
        title: String,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let list_idx = self.list_idx(&list_id)?;
        let at_top = self.board.meta.new_card_position == NewCardPosition::Top;
        let mut card = Card::new(title);
        card.position = if at_top {
            self.first_position(&list_id)
        } else {
            self.next_position(&list_id)
        };
        card.list_id = list_id;
        card.log("Created");
        pending.push(PendingWrite::card(&card));
        self.last_added_card_id = Some(card.id.clone());
        self.board.cards.insert(card.id.clone(), card);
        self.rebuild_list(list_idx);

        // Selection follows the new card — it is non-archived and first/last
        // in the list, so its visible ordinal is the first/last visible slot.
        self.board.selected_list = list_idx;
        let ordinal = if at_top {
            0
        } else {
            self.board
                .visible_cards(list_idx, None)
                .len()
                .saturating_sub(1)
        };
        if let Some(slot) = self.board.selected_card.get_mut(list_idx) {
            *slot = ordinal;
        }
        if at_top && let Some(offset) = self.board.scroll_offset.get(list_idx) {
            offset.set(0);
        }
        Ok(())
    }

    fn add_list(&mut self, name: String, pending: &mut Vec<PendingWrite>) {
        let meta = ListMeta {
            id: ListId::generate(),
            name: tabs::expand(&name),
            archived: false,
        };
        self.board.lists.push(CardList {
            id: meta.id.clone(),
            name: meta.name.clone(),
            card_ids: Vec::new(),
        });
        self.board.meta.lists.push(meta);
        self.board.selected_card.push(0);
        self.board.scroll_offset.push(Cell::new(0));
        // Selection follows the new list.
        self.board.selected_list = self.board.lists.len() - 1;
        pending.push(PendingWrite::Board);
    }

    fn archive_list(
        &mut self,
        list_id: &ListId,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let list_idx = self.list_idx(list_id)?;
        // Flip the ListMeta flag; Cards keep their list_id and reappear on
        // restore. Drop the active-list view row.
        if let Ok(meta) = self.list_meta_mut(list_id) {
            meta.archived = true;
        }
        self.board.lists.remove(list_idx);
        self.board.selected_card.remove(list_idx);
        self.board.scroll_offset.remove(list_idx);
        let remaining = self.board.lists.len();
        if self.board.selected_list > 0 && self.board.selected_list >= remaining {
            self.board.selected_list = remaining.saturating_sub(1);
        }
        pending.push(PendingWrite::Board);
        Ok(())
    }

    fn restore_list(
        &mut self,
        list_id: ListId,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        let meta = self.list_meta_mut(&list_id)?;
        meta.archived = false;
        let name = meta.name.clone();
        // Cards were never moved; rebuild the active-list row from them.
        let card_ids = ordered_card_ids(&list_id, &self.board.cards);
        self.board.lists.push(CardList {
            id: list_id,
            name,
            card_ids,
        });
        self.board.selected_card.push(0);
        self.board.scroll_offset.push(Cell::new(0));
        pending.push(PendingWrite::Board);
        Ok(())
    }

    /// Renaming onto another label's name merges: the renamed label is
    /// removed and its cards carry the existing one instead.
    fn rename_label(
        &mut self,
        label_id: &LabelId,
        name: String,
        pending: &mut Vec<PendingWrite>,
    ) -> Result<(), BoardEditorError> {
        // Expanded first, so `a\tb` merges onto an existing `a   b`.
        let name = tabs::expand(&name);
        let namesake = self
            .board
            .meta
            .labels
            .iter()
            .find(|l| l.id != *label_id && l.name == name)
            .map(|l| l.id.clone());
        match namesake {
            Some(target) => self.merge_label(label_id, &target, pending),
            None => {
                self.label_mut(label_id)?.name = name;
                pending.push(PendingWrite::Board);
                Ok(())
            }
        }
    }
}
