use super::*;
use crate::model::id::{CardId, LabelId};

impl BoardEditor {
    // ── Selection verbs (ADR-0002: direct methods, not Commands) ──────────

    pub fn select_list_left(&mut self) {
        self.board.selected_list = self.board.selected_list.saturating_sub(1);
    }

    pub fn select_list_right(&mut self) {
        if self.board.selected_list < self.board.lists.len().saturating_sub(1) {
            self.board.selected_list += 1;
        }
    }

    /// Move selection down to the next visible Card (next match when a
    /// search is active).
    pub fn select_card_down(&mut self, search: Option<&str>) {
        self.select_adjacent_card(search, true);
    }

    /// Move selection up to the previous visible Card (previous match when
    /// a search is active).
    pub fn select_card_up(&mut self, search: Option<&str>) {
        self.select_adjacent_card(search, false);
    }

    /// `selected_card` is an ordinal into the non-archived visible cards; we
    /// step in raw-index space (so search can skip archived *and*
    /// non-matching cards), then convert back to that ordinal.
    fn select_adjacent_card(&mut self, search: Option<&str>, downwards: bool) {
        let li = self.board.selected_list;
        let cur_ord = self.board.selected_card.get(li).copied().unwrap_or(0);
        let Some(&cur_raw) = self.board.visible_cards(li, None).get(cur_ord) else {
            return;
        };
        let candidates = self.board.visible_cards(li, search);
        let target = if downwards {
            candidates.iter().find(|&&raw| raw > cur_raw)
        } else {
            candidates.iter().rev().find(|&&raw| raw < cur_raw)
        };
        if let Some(&raw) = target
            && let Some(ord) = self.ordinal_of_raw(li, raw)
        {
            self.board.selected_card[li] = ord;
        }
    }

    /// The `selected_card` ordinal of the Card at raw index `raw` in list `li`.
    fn ordinal_of_raw(&self, li: usize, raw: usize) -> Option<usize> {
        self.board
            .visible_cards(li, None)
            .iter()
            .position(|&r| r == raw)
    }

    pub fn select_first_card(&mut self) {
        let li = self.board.selected_list;
        if let Some(slot) = self.board.selected_card.get_mut(li) {
            *slot = 0;
        }
    }

    pub fn select_last_card(&mut self) {
        let li = self.board.selected_list;
        let max = self.board.visible_card_count(li).saturating_sub(1);
        if let Some(slot) = self.board.selected_card.get_mut(li) {
            *slot = max;
        }
    }

    /// Show only cards with this label (`None` clears the filter) and select
    /// the first one that is still visible.
    pub fn set_label_filter(&mut self, label: Option<LabelId>) {
        self.board.label_filter = label;
        if self.board.label_filter.is_some() {
            self.select_first_match("");
        }
    }

    /// Jump to the first Card matching `query` anywhere on the board.
    pub fn select_first_match(&mut self, query: &str) {
        let first_match = (0..self.board.lists.len()).find_map(|li| {
            let raw = *self.board.visible_cards(li, Some(query)).first()?;
            Some((li, raw))
        });
        let Some((li, raw)) = first_match else {
            return;
        };
        self.board.selected_list = li;
        if let Some(ord) = self.ordinal_of_raw(li, raw) {
            self.board.selected_card[li] = ord;
        }
    }

    /// Focus the card with id `card_id`, if it exists and is visible (non-archived).
    /// If `search` is provided, the card must also match the active search.
    /// Returns true if the card was found and focused, or false if not found.
    pub fn focus_card(&mut self, card_id: &CardId, search: Option<&str>) -> bool {
        for (li, list) in self.board.lists.iter().enumerate() {
            let visible_all = self.board.visible_cards(li, None);
            let Some(ord) = visible_all
                .iter()
                .position(|&raw| list.card_ids.get(raw) == Some(card_id))
            else {
                continue;
            };
            if let Some(q) = search
                && !self
                    .board
                    .visible_cards(li, Some(q))
                    .contains(&visible_all[ord])
            {
                continue;
            }
            self.board.selected_list = li;
            self.board.selected_card[li] = ord;
            self.board.clamp_selection();
            return true;
        }
        false
    }

    // ── Card Detail cursor verbs ───────────────────────────────────────────

    pub fn reset_detail_cursor(&mut self) {
        self.board.detail_item_idx = 0;
        self.board.detail_scroll = 0;
    }

    pub fn detail_item_up(&mut self) {
        self.board.detail_item_idx = self.board.detail_item_idx.saturating_sub(1);
    }

    /// Move the detail cursor down, clamped to the current Card's checklist.
    pub fn detail_item_down(&mut self) {
        let len = self.board.current_card().map_or(0, |c| c.checklist.len());
        if self.board.detail_item_idx < len.saturating_sub(1) {
            self.board.detail_item_idx += 1;
        }
    }

    /// Scroll the description pane by `step`, clamped to `max_scroll`
    /// (reported by the renderer). The stored value is clamped first so a
    /// position that ran past the rendered max (e.g. after a layout change)
    /// responds to the very next key press instead of eating presses.
    pub fn scroll_detail(&mut self, step: usize, down: bool, max_scroll: usize) {
        let current = self.board.detail_scroll.min(max_scroll);
        self.board.detail_scroll = if down {
            (current + step).min(max_scroll)
        } else {
            current.saturating_sub(step)
        };
    }
}
