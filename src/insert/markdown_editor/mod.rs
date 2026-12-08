//! Description editor — multi-line markdown editing with list
//! auto-continuation, renumbering, and markdown formatting shortcuts.
//! The textarea widget renders itself (soft wrap, scroll, selection);
//! the text is highlighted like the markdown preview (`highlight.rs`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use tui_textarea::CursorMove;

use super::alert_edit;
use super::emphasis;
use super::line_input::{LineKey, has_ctrl_or_cmd};
use super::table_edit::{self, grouped};
use super::text_area_input::TextAreaInput;
use super::{InsertHandler, InsertOutcome, InsertSurface};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::dialog::confirm_cancel_edit::ConfirmCancelEdit;
use crate::footnote;
use crate::model::id::CardId;
pub use find::{FindFocus, FindState};
use find::{FindHistory, repeat_search, selected_single_line};
use footnotes::*;
pub(crate) use lists::*;
pub(crate) use normalize::*;

pub mod find;
mod footnotes;
mod highlight;
mod lists;
mod normalize;
#[cfg(test)]
mod tests;

const NEST_INDENT: usize = 3;

pub struct MarkdownEditor {
    pub input: TextAreaInput,
    pub card_id: CardId,
    /// `Ctrl+T` was pressed inside a table; the next key picks the table edit.
    table_chord: bool,
    /// `Ctrl+G` was pressed inside a quote; the next key picks the alert kind.
    alert_chord: bool,
    /// Paste mode: keys and pastes insert plain text (no list continuation,
    /// renumbering or table reflow) until the text is normalized on leaving.
    paste_mode: bool,
    /// Active Find / Find & Replace bar state, if open.
    find: Option<FindState>,
    /// Last search query/replacement/options for `F3` and reopening `Ctrl+F`.
    find_history: FindHistory,
    /// Board accent: headings and list markers, as in the read view.
    accent: Color,
    /// Hash of the text the syntax highlights were built for.
    highlighted: Option<u64>,
}

impl MarkdownEditor {
    pub fn new(card_id: CardId, initial: &str, accent: Color) -> Self {
        let mut input = TextAreaInput::from_initial(initial);
        input.textarea.move_cursor(CursorMove::Bottom);
        input.textarea.move_cursor(CursorMove::End);
        let mut editor = Self {
            input,
            card_id,
            table_chord: false,
            alert_chord: false,
            paste_mode: false,
            find: None,
            find_history: FindHistory::default(),
            accent,
            highlighted: None,
        };
        editor.refresh_highlights();
        editor
    }

    pub fn find_state(&self) -> Option<&FindState> {
        self.find.as_ref()
    }

    /// Put the cursor at `(row, col)` (clamped if the text got shorter).
    pub fn restore(&mut self, (row, col): (usize, usize)) {
        let clamp = |n: usize| n.min(u16::MAX as usize) as u16;
        self.input
            .textarea
            .move_cursor(CursorMove::Jump(clamp(row), clamp(col)));
    }

    pub fn paste_mode(&self) -> bool {
        self.paste_mode
    }

    /// Normalize before a save and say whether there is anything to save.
    /// Untouched text is left as it is (a cursor-only session must not rewrite
    /// the card); leaving paste mode normalizes by itself.
    fn normalize_for_save(&mut self) -> bool {
        let was_paste = self.paste_mode;
        self.leave_paste_mode();
        if !self.input.is_modified() {
            return false;
        }
        if !was_paste {
            grouped(&mut self.input.textarea, None, normalize);
        }
        true
    }

    /// Leave paste mode (if on) and normalize the whole text as one undo step.
    fn leave_paste_mode(&mut self) {
        if std::mem::take(&mut self.paste_mode) {
            grouped(&mut self.input.textarea, None, normalize);
        }
    }
}

impl InsertHandler for MarkdownEditor {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        let outcome = self.dispatch_key(key);
        self.refresh_highlights();
        outcome
    }

    fn handle_paste(&mut self, text: &str) -> InsertOutcome {
        if self.find.is_some() {
            self.paste_into_find(text);
        } else {
            self.paste_text(text);
        }
        self.refresh_highlights();
        InsertOutcome::Stay
    }

    fn surface(&self) -> InsertSurface {
        InsertSurface::CardDetail
    }
    fn title(&self) -> &str {
        "Edit Description"
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl MarkdownEditor {
    pub fn copy_selection(&mut self) {
        if self.input.textarea.is_selecting() {
            self.input.textarea.copy();
            let text = self.input.textarea.yank_text();
            crate::app::copy_to_system_clipboard(&text);
        }
    }

    pub fn cut_selection(&mut self) {
        if self.input.textarea.is_selecting() {
            grouped(&mut self.input.textarea, None, |ta| {
                ta.cut();
                renumber_all(ta);
                table_edit::reformat_at_cursor(ta);
            });
            let text = self.input.textarea.yank_text();
            crate::app::copy_to_system_clipboard(&text);
        }
    }

    pub fn paste_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let raw = self.paste_mode;
        grouped(&mut self.input.textarea, None, |ta| {
            // Tabs become spaces from the column the paste lands at.
            let ((row, col), _) = ta.selection_range().unwrap_or((ta.cursor(), ta.cursor()));
            let line = &ta.lines()[row];
            let prefix: String = line.chars().take(col).collect();
            ta.set_yank_text(crate::tabs::expand_from(
                &normalized,
                crate::tabs::columns(&prefix),
            ));
            ta.paste();
            if !raw {
                renumber_all(ta);
                table_edit::reformat_at_cursor(ta);
            }
        });
    }

    pub fn paste_from_clipboard(&mut self) {
        if let Some(text) = crate::app::get_from_system_clipboard()
            && !text.is_empty()
        {
            self.paste_text(&text);
            return;
        }
        let raw = self.paste_mode;
        grouped(&mut self.input.textarea, None, |ta| {
            ta.paste();
            if !raw {
                renumber_all(ta);
                table_edit::reformat_at_cursor(ta);
            }
        });
    }

    /// `Ctrl+N`: in a footnote definition, jump to its first reference; elsewhere
    /// insert the next numbered reference and jump to its new definition at the
    /// bottom, ready to type.
    fn footnote(&mut self) -> InsertOutcome {
        let ta = &mut self.input.textarea;
        let (row, _) = ta.cursor();
        if let Some(def) = footnote::definition_at(ta.lines(), row) {
            let Some((r, c)) = footnote::first_ref(ta.lines(), &def.label) else {
                return InsertOutcome::StayWithStatus(Some(format!(
                    "No reference to [^{}]",
                    def.label
                )));
            };
            ta.cancel_selection();
            let end = c + 3 + def.label.chars().count();
            ta.move_cursor(CursorMove::Jump(r as u16, end as u16));
            return InsertOutcome::Stay;
        }
        grouped(ta, None, insert_footnote);
        InsertOutcome::Stay
    }

    fn table_chord_key(&mut self, key: KeyEvent) -> InsertOutcome {
        let refused = table_edit::chord_op(key)
            .and_then(|op| table_edit::run_op(&mut self.input.textarea, op));
        InsertOutcome::StayWithStatus(refused)
    }

    fn save(&mut self) -> InsertOutcome {
        if !self.normalize_for_save() {
            // Nothing but maybe the cursor moved: not worth a save.
            return InsertOutcome::Stay;
        }
        let body = self.input.current_text();
        self.input.original = body.clone();
        InsertOutcome::Save(Command::EditCardDescription {
            card_id: self.card_id.clone(),
            body,
            cursor: Some(self.input.textarea.cursor()),
        })
    }

    fn save_and_close(&mut self) -> InsertOutcome {
        if !self.normalize_for_save() {
            return InsertOutcome::Cancel;
        }
        let body = self.input.current_text();
        InsertOutcome::Confirm(Command::EditCardDescription {
            card_id: self.card_id.clone(),
            body,
            cursor: Some(self.input.textarea.cursor()),
        })
    }

    fn open_find(&mut self, replace_mode: bool) {
        if let Some(f) = self.find.as_mut() {
            if replace_mode {
                f.replace_mode = true;
                f.focus = if f.query.buffer.is_empty() {
                    FindFocus::Query
                } else {
                    FindFocus::Replace
                };
            } else {
                f.focus = FindFocus::Query;
            }
            return;
        }

        let sel = selected_single_line(&self.input.textarea);
        let anchor = if sel.is_some() {
            self.input
                .textarea
                .selection_range()
                .map(|(start, _)| start)
                .unwrap_or_else(|| self.input.textarea.cursor())
        } else {
            self.input.textarea.cursor()
        };
        let (initial_query, focus_replace) = match sel {
            Some(text) => {
                let q = if self.find_history.use_regex {
                    regex::escape(&text)
                } else {
                    text
                };
                (q, replace_mode)
            }
            None => (self.find_history.query.clone(), false),
        };
        let mut state = FindState::open(
            &initial_query,
            &self.find_history.replace,
            replace_mode,
            focus_replace,
            self.find_history.case_sensitive,
            self.find_history.use_regex,
            anchor,
        );
        state.refresh(&mut self.input.textarea);
        self.find_history.query = state.query.buffer.clone();
        self.find = Some(state);
    }

    fn close_find(&mut self) {
        if let Some(f) = self.find.take() {
            self.find_history.query = f.query.buffer;
            self.find_history.replace = f.replace.buffer;
            self.find_history.case_sensitive = f.case_sensitive;
            self.find_history.use_regex = f.use_regex;
            let _ = self.input.textarea.set_search_pattern("");
        }
    }

    fn sync_find_history(&mut self) {
        if let Some(f) = self.find.as_ref() {
            self.find_history.query = f.query.buffer.clone();
            self.find_history.replace = f.replace.buffer.clone();
            self.find_history.case_sensitive = f.case_sensitive;
            self.find_history.use_regex = f.use_regex;
        }
    }

    fn paste_into_find(&mut self, text: &str) {
        let single_line = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
        if single_line.is_empty() {
            return;
        }
        let Some(f) = self.find.as_mut() else {
            return;
        };
        match f.focus {
            FindFocus::Query => {
                f.query.buffer.insert_str(f.query.cursor, &single_line);
                f.query.cursor += single_line.len();
                f.refresh(&mut self.input.textarea);
                self.sync_find_history();
            }
            FindFocus::Replace => {
                f.replace.buffer.insert_str(f.replace.cursor, &single_line);
                f.replace.cursor += single_line.len();
                self.sync_find_history();
            }
            _ => {}
        }
    }

    fn handle_find_key(&mut self, key: KeyEvent) -> InsertOutcome {
        match (key.code, key.modifiers) {
            (KeyCode::Esc, _) => {
                self.close_find();
                return InsertOutcome::Stay;
            }
            (KeyCode::F(1), _) => return InsertOutcome::Help,
            (KeyCode::Char('h' | '?' | '/'), m) if has_ctrl_or_cmd(m) => {
                return InsertOutcome::Help;
            }
            (KeyCode::Char('s'), m) if has_ctrl_or_cmd(m) => {
                self.close_find();
                return self.save();
            }
            (KeyCode::Char('q'), m) if has_ctrl_or_cmd(m) => {
                self.close_find();
                return self.save_and_close();
            }
            (KeyCode::Char('f'), m) if has_ctrl_or_cmd(m) => {
                self.open_find(false);
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('r'), m) if has_ctrl_or_cmd(m) => {
                self.open_find(true);
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('z'), m) if has_ctrl_or_cmd(m) && m.contains(KeyModifiers::SHIFT) => {
                self.input.textarea.redo();
                if let Some(f) = self.find.as_mut() {
                    f.refresh(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('z'), m) if has_ctrl_or_cmd(m) => {
                self.input.textarea.undo();
                if let Some(f) = self.find.as_mut() {
                    f.refresh(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('y'), m) if has_ctrl_or_cmd(m) => {
                self.input.textarea.redo();
                if let Some(f) = self.find.as_mut() {
                    f.refresh(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Tab, m) if !m.contains(KeyModifiers::SHIFT) => {
                if let Some(f) = self.find.as_mut() {
                    f.focus_next();
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::BackTab, _) | (KeyCode::Tab, _) => {
                if let Some(f) = self.find.as_mut() {
                    f.focus_prev();
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::F(3), m) if m.contains(KeyModifiers::SHIFT) => {
                if let Some(f) = self.find.as_mut() {
                    f.prev_match(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::F(3), _) | (KeyCode::Down, _) => {
                if let Some(f) = self.find.as_mut() {
                    f.next_match(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Up, _) => {
                if let Some(f) = self.find.as_mut() {
                    f.prev_match(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Enter, m) if m.contains(KeyModifiers::SHIFT) => {
                if let Some(f) = self.find.as_mut() {
                    f.prev_match(&mut self.input.textarea);
                }
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('c' | 'C'), m) if m.contains(KeyModifiers::ALT) => {
                if let Some(f) = self.find.as_mut() {
                    f.case_sensitive = !f.case_sensitive;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
                return InsertOutcome::Stay;
            }
            (KeyCode::F(4), _) => {
                if let Some(f) = self.find.as_mut() {
                    f.case_sensitive = !f.case_sensitive;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('x' | 'X'), m) if m.contains(KeyModifiers::ALT) => {
                if let Some(f) = self.find.as_mut() {
                    f.use_regex = !f.use_regex;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
                return InsertOutcome::Stay;
            }
            (KeyCode::F(5), _) => {
                if let Some(f) = self.find.as_mut() {
                    f.use_regex = !f.use_regex;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
                return InsertOutcome::Stay;
            }
            (KeyCode::Char('a' | 'A'), m) if m.contains(KeyModifiers::ALT) => {
                return self.run_replace_all();
            }
            (KeyCode::Char('g'), m) if has_ctrl_or_cmd(m) => {
                return self.run_replace_all();
            }
            _ => {}
        }

        let focus = self.find.as_ref().map(|f| f.focus);
        match focus {
            Some(FindFocus::Query) => match self.find.as_mut().unwrap().query.handle_key(key) {
                LineKey::Edited => {
                    if let Some(f) = self.find.as_mut() {
                        f.refresh(&mut self.input.textarea);
                    }
                    self.sync_find_history();
                }
                LineKey::Confirm => {
                    if let Some(f) = self.find.as_mut() {
                        f.next_match(&mut self.input.textarea);
                    }
                }
                LineKey::Cancel => self.close_find(),
                LineKey::Ignored => {}
            },
            Some(FindFocus::Replace) => match self.find.as_mut().unwrap().replace.handle_key(key) {
                LineKey::Edited => self.sync_find_history(),
                LineKey::Confirm => {
                    let paste_mode = self.paste_mode;
                    if let Some(f) = self.find.as_mut() {
                        f.replace_current(&mut self.input.textarea, paste_mode);
                    }
                }
                LineKey::Cancel => self.close_find(),
                LineKey::Ignored => {}
            },
            Some(FindFocus::ReplaceOne)
                if matches!(key.code, KeyCode::Enter | KeyCode::Char(' ')) =>
            {
                let paste_mode = self.paste_mode;
                if let Some(f) = self.find.as_mut() {
                    f.replace_current(&mut self.input.textarea, paste_mode);
                }
            }
            Some(FindFocus::ReplaceAll)
                if matches!(key.code, KeyCode::Enter | KeyCode::Char(' ')) =>
            {
                return self.run_replace_all();
            }
            Some(FindFocus::CaseSensitive)
                if matches!(key.code, KeyCode::Enter | KeyCode::Char(' ')) =>
            {
                if let Some(f) = self.find.as_mut() {
                    f.case_sensitive = !f.case_sensitive;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
            }
            Some(FindFocus::Regex) if matches!(key.code, KeyCode::Enter | KeyCode::Char(' ')) => {
                if let Some(f) = self.find.as_mut() {
                    f.use_regex = !f.use_regex;
                    f.refresh(&mut self.input.textarea);
                }
                self.sync_find_history();
            }
            _ => {}
        }
        InsertOutcome::Stay
    }

    fn run_replace_all(&mut self) -> InsertOutcome {
        let paste_mode = self.paste_mode;
        let Some(f) = self.find.as_mut() else {
            return InsertOutcome::Stay;
        };
        if !f.replace_mode {
            return InsertOutcome::Stay;
        }
        let n = f.replace_all(&mut self.input.textarea, paste_mode);
        let msg = if n == 0 {
            "No matches to replace".into()
        } else if n == 1 {
            "Replaced 1 occurrence".into()
        } else {
            format!("Replaced {n} occurrences")
        };
        InsertOutcome::StayWithStatus(Some(msg))
    }

    fn dispatch_key(&mut self, key: KeyEvent) -> InsertOutcome {
        if self.find.is_some() {
            return self.handle_find_key(key);
        }
        if std::mem::take(&mut self.table_chord) {
            return self.table_chord_key(key);
        }
        if std::mem::take(&mut self.alert_chord) {
            let refused = alert_edit::chord_kind(key).and_then(|kind| {
                grouped(&mut self.input.textarea, None, |ta| {
                    alert_edit::set(ta, kind)
                })
            });
            return InsertOutcome::StayWithStatus(refused);
        }
        if let Some(op) = table_edit::alt_op(key)
            && !self.paste_mode
            && table_edit::in_table(&self.input.textarea)
        {
            let refused = table_edit::run_op(&mut self.input.textarea, op);
            return InsertOutcome::StayWithStatus(refused);
        }
        match (key.code, key.modifiers) {
            (KeyCode::Char('f'), m) if has_ctrl_or_cmd(m) => {
                self.open_find(false);
                InsertOutcome::Stay
            }
            (KeyCode::Char('r'), m) if has_ctrl_or_cmd(m) => {
                self.open_find(true);
                InsertOutcome::Stay
            }
            (KeyCode::F(3), m) => {
                let forward = !m.contains(KeyModifiers::SHIFT);
                if !repeat_search(&mut self.input.textarea, &self.find_history, forward)
                    && !self.find_history.query.is_empty()
                {
                    return InsertOutcome::StayWithStatus(Some("No matches".into()));
                }
                InsertOutcome::Stay
            }
            (KeyCode::Char('p'), m) if has_ctrl_or_cmd(m) => {
                if self.paste_mode {
                    self.leave_paste_mode();
                    InsertOutcome::StayWithStatus(Some("Paste mode off".into()))
                } else {
                    self.paste_mode = true;
                    InsertOutcome::StayWithStatus(Some("Paste mode on".into()))
                }
            }
            (KeyCode::Char('s'), m) if has_ctrl_or_cmd(m) => self.save(),
            (KeyCode::Char('q'), m) if has_ctrl_or_cmd(m) => self.save_and_close(),
            (KeyCode::Esc, _) => {
                if self.input.is_modified() {
                    InsertOutcome::OpenDialogOverInsert(Box::new(ConfirmCancelEdit))
                } else {
                    InsertOutcome::Cancel
                }
            }
            (KeyCode::F(1), _) => InsertOutcome::Help,
            (KeyCode::Char('h'), m) if has_ctrl_or_cmd(m) => InsertOutcome::Help,
            (KeyCode::Char('?' | '/'), m) if has_ctrl_or_cmd(m) => InsertOutcome::Help,
            (KeyCode::Char('z'), m) if has_ctrl_or_cmd(m) && m.contains(KeyModifiers::SHIFT) => {
                self.input.textarea.redo();
                InsertOutcome::Stay
            }
            (KeyCode::Char('z'), m) if has_ctrl_or_cmd(m) => {
                self.input.textarea.undo();
                InsertOutcome::Stay
            }
            (KeyCode::Char('y'), m) if has_ctrl_or_cmd(m) => {
                self.input.textarea.redo();
                InsertOutcome::Stay
            }
            (KeyCode::Char('c'), m) if has_ctrl_or_cmd(m) => {
                self.copy_selection();
                InsertOutcome::Stay
            }
            (KeyCode::Char('x'), m) if has_ctrl_or_cmd(m) => {
                self.cut_selection();
                InsertOutcome::Stay
            }
            (KeyCode::Char('v'), m) if has_ctrl_or_cmd(m) => {
                self.paste_from_clipboard();
                InsertOutcome::Stay
            }
            (KeyCode::Insert, m) if m.contains(KeyModifiers::SHIFT) => {
                self.paste_from_clipboard();
                InsertOutcome::Stay
            }
            (KeyCode::Insert, m) if has_ctrl_or_cmd(m) => {
                self.copy_selection();
                InsertOutcome::Stay
            }
            (KeyCode::Delete, m) if m.contains(KeyModifiers::SHIFT) => {
                self.cut_selection();
                InsertOutcome::Stay
            }
            (KeyCode::Char('a'), m) if m.contains(KeyModifiers::SUPER) => {
                self.input.textarea.select_all();
                InsertOutcome::Stay
            }
            (KeyCode::Char('g'), m)
                if m.contains(KeyModifiers::CONTROL)
                    && !self.paste_mode
                    && alert_edit::in_quote(&self.input.textarea) =>
            {
                self.alert_chord = true;
                InsertOutcome::StayWithStatus(Some(alert_edit::CHORD_HINT.into()))
            }
            (KeyCode::Char('b'), m) if has_ctrl_or_cmd(m) => {
                grouped(&mut self.input.textarea, None, |ta| {
                    emphasis::toggle(ta, emphasis::BOLD)
                });
                InsertOutcome::Stay
            }
            // Ctrl+I is Tab on a terminal, so italic lives on Ctrl+E (emphasis); Cmd+I
            // still reaches here as 'i' on terminals that report Super.
            (KeyCode::Char('e' | 'i'), m) if has_ctrl_or_cmd(m) => {
                grouped(&mut self.input.textarea, None, |ta| {
                    emphasis::toggle(ta, emphasis::ITALIC)
                });
                InsertOutcome::Stay
            }
            (KeyCode::Char('k'), m) if has_ctrl_or_cmd(m) => {
                grouped(&mut self.input.textarea, None, |ta| {
                    wrap_selection_or_insert(ta, "`", "`")
                });
                InsertOutcome::Stay
            }
            (KeyCode::Char('n'), m) if has_ctrl_or_cmd(m) => self.footnote(),
            (KeyCode::Char('l'), m) if has_ctrl_or_cmd(m) => {
                insert_at_line_start(&mut self.input.textarea, "- ");
                InsertOutcome::Stay
            }
            (KeyCode::Char('t'), m) if has_ctrl_or_cmd(m) && !self.paste_mode => {
                if table_edit::in_table(&self.input.textarea) {
                    self.table_chord = true;
                    return InsertOutcome::StayWithStatus(Some(table_edit::CHORD_HINT.into()));
                }
                table_edit::insert_skeleton(&mut self.input.textarea);
                InsertOutcome::Stay
            }
            (KeyCode::Enter | KeyCode::Tab, _) if self.paste_mode => {
                self.input.textarea.input(key);
                InsertOutcome::Stay
            }
            (KeyCode::Enter, _) => {
                let ta = &mut self.input.textarea;
                if !table_edit::enter(ta) {
                    grouped(ta, None, handle_enter_in_list);
                }
                InsertOutcome::Stay
            }
            (KeyCode::Tab, m) if !m.contains(KeyModifiers::SHIFT) => {
                let ta = &mut self.input.textarea;
                if !table_edit::in_table(ta) && grouped(ta, None, |ta| shift_selection(ta, true)) {
                    return InsertOutcome::Stay;
                }
                if !table_edit::tab(ta, false) && !grouped(ta, None, handle_tab_nest) {
                    ta.input(key);
                }
                InsertOutcome::Stay
            }
            (KeyCode::BackTab, _) | (KeyCode::Tab, _) => {
                let ta = &mut self.input.textarea;
                if !table_edit::in_table(ta) && grouped(ta, None, |ta| shift_selection(ta, false)) {
                    return InsertOutcome::Stay;
                }
                if !table_edit::tab(ta, true) {
                    grouped(ta, None, handle_shift_tab_unnest);
                }
                InsertOutcome::Stay
            }
            _ => {
                self.type_key(key);
                InsertOutcome::Stay
            }
        }
    }
}

impl MarkdownEditor {
    /// An ordinary editing key. Edits inside a table reflow it; edits that add or
    /// remove lines renumber lists. Both join the key's edit into one undo step.
    fn type_key(&mut self, key: KeyEvent) {
        if self.paste_mode {
            self.input.textarea.input(key);
            return;
        }
        let ta = &mut self.input.textarea;
        if matches!(key.code, KeyCode::Char(_))
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            table_edit::snap_into_row(ta);
        }
        let cell_key = table_edit::cell_key(ta);
        if cell_key.is_some() {
            ta.break_undo_run();
        }
        let mark = ta.undo_mark();
        let lines_before = ta.lines().len();
        if !ta.input(key) {
            return;
        }
        let reformatted = table_edit::reformat_at_cursor(ta);
        let lines_changed = ta.lines().len() != lines_before;
        if lines_changed {
            renumber_all(ta);
        }
        if reformatted || lines_changed {
            ta.undo_group_since(mark, cell_key);
        }
    }
}

fn wrap_selection_or_insert(
    textarea: &mut tui_textarea::TextArea<'static>,
    prefix: &str,
    suffix: &str,
) {
    if textarea.is_selecting() {
        textarea.cut();
        let selected = textarea.yank_text().to_string();
        textarea.insert_str(format!("{prefix}{selected}{suffix}"));
    } else {
        textarea.insert_str(format!("{prefix}{suffix}"));
        for _ in 0..suffix.len() {
            textarea.move_cursor(CursorMove::Back);
        }
    }
}

fn insert_at_line_start(textarea: &mut tui_textarea::TextArea<'static>, prefix: &str) {
    textarea.move_cursor(CursorMove::Head);
    textarea.insert_str(prefix);
}
