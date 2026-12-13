//! Description editor — multi-line markdown editing with list
//! auto-continuation, renumbering, and markdown formatting shortcuts.
//! The textarea widget renders itself (soft wrap, scroll, selection);
//! the text is highlighted like the markdown preview (`highlight.rs`).

use std::cell::Cell;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use tui_textarea::{CursorMove, TextArea};

use super::alert_edit;
use super::emphasis;
use super::line_input::has_ctrl_or_cmd;
use super::table_edit::{self, grouped};
use super::text_area_input::TextAreaInput;
use super::{InsertHandler, InsertOutcome, InsertSurface};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::dialog::confirm_cancel_edit::ConfirmCancelEdit;
use crate::footnote;
use crate::model::id::CardId;
use crate::outline::TocPeek;
use crate::tabs;
use crate::text_units::{CharCol, Cursor, Pos};
pub use find::{FindFocus, FindState};
use find::{FindHistory, repeat_search};
use footnotes::insert_footnote;
use lists::{
    handle_enter_in_list, handle_shift_tab_unnest, handle_tab_nest, renumber_all, shift_selection,
};
use normalize::normalize;

pub mod find;
mod footnotes;
mod headings;
mod highlight;
mod lists;
mod normalize;
#[cfg(test)]
mod tests;

/// Spaces per list nesting level.
const NEST_INDENT: CharCol = CharCol::new(3);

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
    /// Full screen (the focus editor) instead of the detail popup.
    focus: bool,
    /// The table of contents shown while navigating by heading.
    toc: TocPeek,
    /// The next render puts the cursor's row at the top of the view (a
    /// heading jumped to). A flag, as only the render knows the wrap width.
    scroll_to_cursor: Cell<bool>,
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
            focus: false,
            toc: TocPeek::default(),
            scroll_to_cursor: Cell::new(false),
        };
        editor.refresh_highlights();
        editor
    }

    pub fn find_state(&self) -> Option<&FindState> {
        self.find.as_ref()
    }

    /// Put the cursor at `(row, char column)` (clamped if the text got shorter).
    pub fn restore(&mut self, (row, col): (usize, usize)) {
        self.input.textarea.jump(Pos::new(row, CharCol::new(col)));
    }

    pub fn paste_mode(&self) -> bool {
        self.paste_mode
    }

    pub fn focus(&self) -> bool {
        self.focus
    }

    pub fn set_focus(&mut self, focus: bool) {
        self.focus = focus;
    }

    /// Start at the beginning of `row` (clamped), shown at the top.
    pub fn open_at(&mut self, row: usize) {
        self.input.textarea.jump(Pos::new(row, CharCol::ZERO));
        self.scroll_to_cursor.set(true);
    }

    pub fn cursor_row(&self) -> usize {
        self.input.textarea.pos().row
    }

    pub fn toc(&self) -> &TocPeek {
        &self.toc
    }

    /// Whether the render should put the cursor's row at the top; asking
    /// clears it.
    pub fn take_scroll_to_cursor(&self) -> bool {
        self.scroll_to_cursor.replace(false)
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

    /// `Ctrl+S`: save and keep editing.
    fn save(&mut self) -> InsertOutcome {
        if !self.normalize_for_save() {
            // Nothing but maybe the cursor moved: not worth a save.
            return InsertOutcome::Stay;
        }
        InsertOutcome::Save(self.edit_command(self.input.current_text()))
    }

    /// `Ctrl+W` (write and close): save and close.
    fn save_and_close(&mut self) -> InsertOutcome {
        if !self.normalize_for_save() {
            return InsertOutcome::Cancel;
        }
        InsertOutcome::Confirm(self.edit_command(self.input.current_text()))
    }

    fn edit_command(&self, body: String) -> Command {
        Command::EditCardDescription {
            card_id: self.card_id.clone(),
            body,
            cursor: Some(self.input.textarea.pos().into()),
        }
    }
}

impl InsertHandler for MarkdownEditor {
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> InsertOutcome {
        let pinned = board.map(|b| b.meta.toc_pinned);
        let outcome = self.dispatch_key(key, pinned);
        self.refresh_highlights();
        outcome
    }

    fn handle_paste(&mut self, text: &str) {
        self.toc.hide();
        if self.find.is_some() {
            self.paste_into_find(text);
        } else {
            self.paste_text(text);
        }
        self.refresh_highlights();
    }

    /// Called right after the `Save` key, so the text is the one saved.
    fn saved(&mut self) {
        self.input.original = self.input.current_text();
    }

    fn tick(&mut self, now: Instant) {
        self.toc.tick(now);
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

// ── Clipboard ────────────────────────────────────────────────────────

impl MarkdownEditor {
    fn copy_selection(&mut self) {
        if self.input.textarea.is_selecting() {
            self.input.textarea.copy();
            let text = self.input.textarea.yank_text();
            crate::app::copy_to_system_clipboard(&text);
        }
    }

    fn cut_selection(&mut self) {
        if self.input.textarea.is_selecting() {
            grouped(&mut self.input.textarea, None, |ta| {
                ta.cut();
                renumber_and_reflow(ta);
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
            let at = ta.selection().map_or(ta.pos(), |(start, _)| start);
            let line = &ta.lines()[at.row];
            let before = &line[..at.col.byte_in(line)];
            ta.set_yank_text(tabs::expand_from(&normalized, tabs::columns(before)));
            ta.paste();
            if !raw {
                renumber_and_reflow(ta);
            }
        });
    }

    fn paste_from_clipboard(&mut self) {
        if let Some(text) = crate::app::get_from_system_clipboard()
            && !text.is_empty()
        {
            self.paste_text(&text);
            return;
        }
        // No system clipboard (or an empty one): paste the editor's own yank.
        let raw = self.paste_mode;
        grouped(&mut self.input.textarea, None, |ta| {
            ta.paste();
            if !raw {
                renumber_and_reflow(ta);
            }
        });
    }
}

// ── Key dispatch ─────────────────────────────────────────────────────

impl MarkdownEditor {
    /// `pinned`: whether the board pins the outline (`None`: no board).
    fn dispatch_key(&mut self, key: KeyEvent, pinned: Option<bool>) -> InsertOutcome {
        if self.find.is_some() {
            return self.handle_find_key(key);
        }
        if std::mem::take(&mut self.table_chord) {
            return self.table_chord_key(key);
        }
        if std::mem::take(&mut self.alert_chord) {
            return self.alert_chord_key(key);
        }
        if let Some(outcome) = self.heading_key(key, pinned) {
            return outcome;
        }
        if let Some(op) = table_edit::alt_op(key)
            && !self.paste_mode
            && table_edit::in_table(&self.input.textarea)
        {
            let refused = table_edit::run_op(&mut self.input.textarea, op);
            return InsertOutcome::StayWithStatus(refused);
        }
        let m = key.modifiers;
        let ctrl = has_ctrl_or_cmd(m);
        let shift = m.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('f') if ctrl => self.open_find(false),
            KeyCode::Char('r') if ctrl => self.open_find(true),
            KeyCode::F(3) => return self.repeat_last_search(!shift),
            KeyCode::Char('p') if ctrl => return self.toggle_paste_mode(),
            KeyCode::Char('s') if ctrl => return self.save(),
            KeyCode::Char('w') if ctrl => return self.save_and_close(),
            // `Q` quits everywhere else, so here it leaves like Esc rather than saving.
            KeyCode::Esc => return self.escape(),
            KeyCode::Char('q') if ctrl => return self.escape(),
            KeyCode::F(1) => return InsertOutcome::Help,
            KeyCode::Char('h' | '?' | '/') if ctrl => return InsertOutcome::Help,
            KeyCode::Char('z') if ctrl && shift => self.redo(),
            KeyCode::Char('z') if ctrl => self.undo(),
            KeyCode::Char('y') if ctrl => self.redo(),
            KeyCode::Char('c') if ctrl => self.copy_selection(),
            KeyCode::Char('x') if ctrl => self.cut_selection(),
            KeyCode::Char('v') if ctrl => self.paste_from_clipboard(),
            KeyCode::Insert if shift => self.paste_from_clipboard(),
            KeyCode::Insert if ctrl => self.copy_selection(),
            KeyCode::Delete if shift => self.cut_selection(),
            KeyCode::Char('a') if m.contains(KeyModifiers::SUPER) => {
                self.input.textarea.select_all();
            }
            KeyCode::Char('g')
                if m.contains(KeyModifiers::CONTROL)
                    && !self.paste_mode
                    && alert_edit::in_quote(&self.input.textarea) =>
            {
                self.alert_chord = true;
                return InsertOutcome::StayWithStatus(Some(alert_edit::CHORD_HINT.into()));
            }
            KeyCode::Char('b') if ctrl => self.toggle_emphasis(emphasis::BOLD),
            // Ctrl+I is Tab on a terminal, so italic lives on Ctrl+E (emphasis); Cmd+I
            // still reaches here as 'i' on terminals that report Super.
            KeyCode::Char('e' | 'i') if ctrl => self.toggle_emphasis(emphasis::ITALIC),
            KeyCode::Char('k') if ctrl => {
                grouped(&mut self.input.textarea, None, |ta| {
                    wrap_selection_or_insert(ta, "`", "`")
                });
            }
            KeyCode::Char('n') if ctrl => return self.footnote(),
            KeyCode::Char('l') if ctrl => insert_at_line_start(&mut self.input.textarea, "- "),
            KeyCode::Char('t') if ctrl && !self.paste_mode => return self.table_key(),
            KeyCode::Enter | KeyCode::Tab if self.paste_mode => {
                self.input.textarea.input(key);
            }
            KeyCode::Enter => self.enter(),
            KeyCode::Tab if !shift => self.tab(key, false),
            KeyCode::BackTab | KeyCode::Tab => self.tab(key, true),
            _ => self.type_key(key),
        }
        InsertOutcome::Stay
    }

    /// `Esc`/`Ctrl+Q`: close, but ask first when there are unsaved changes.
    fn escape(&self) -> InsertOutcome {
        if self.input.is_modified() {
            InsertOutcome::OpenDialogOverInsert(Box::new(ConfirmCancelEdit))
        } else {
            InsertOutcome::Cancel
        }
    }

    /// The matches of an open Find bar follow undo and redo.
    fn undo(&mut self) {
        self.input.textarea.undo();
        self.with_find(FindState::refresh);
    }

    fn redo(&mut self) {
        self.input.textarea.redo();
        self.with_find(FindState::refresh);
    }

    /// `F3` / `Shift+F3` with the bar closed: repeat the last search.
    fn repeat_last_search(&mut self, forward: bool) -> InsertOutcome {
        let found = repeat_search(&mut self.input.textarea, &self.find_history, forward);
        if !found && !self.find_history.query.is_empty() {
            return InsertOutcome::StayWithStatus(Some("No matches".into()));
        }
        InsertOutcome::Stay
    }

    fn toggle_paste_mode(&mut self) -> InsertOutcome {
        let status = if self.paste_mode {
            self.leave_paste_mode();
            "Paste mode off"
        } else {
            self.paste_mode = true;
            "Paste mode on"
        };
        InsertOutcome::StayWithStatus(Some(status.into()))
    }

    fn toggle_emphasis(&mut self, kind: usize) {
        grouped(&mut self.input.textarea, None, |ta| {
            emphasis::toggle(ta, kind)
        });
    }

    /// `Ctrl+N`: in a footnote definition, jump to its first reference; elsewhere
    /// insert the next numbered reference and jump to its new definition at the
    /// bottom, ready to type.
    fn footnote(&mut self) -> InsertOutcome {
        let ta = &mut self.input.textarea;
        let row = ta.pos().row;
        if let Some(def) = footnote::definition_at(ta.lines(), row) {
            let Some(at) = footnote::first_ref(ta.lines(), &def.label) else {
                return InsertOutcome::StayWithStatus(Some(format!(
                    "No reference to [^{}]",
                    def.label
                )));
            };
            ta.cancel_selection();
            // Behind the reference's closing bracket.
            let end = at.col + CharCol::count(&format!("[^{}]", def.label));
            ta.jump(Pos::new(at.row, end));
            return InsertOutcome::Stay;
        }
        grouped(ta, None, insert_footnote);
        InsertOutcome::Stay
    }

    /// `Ctrl+T`: inside a table it arms the chord for a table edit, elsewhere
    /// it inserts an empty table.
    fn table_key(&mut self) -> InsertOutcome {
        if table_edit::in_table(&self.input.textarea) {
            self.table_chord = true;
            return InsertOutcome::StayWithStatus(Some(table_edit::CHORD_HINT.into()));
        }
        table_edit::insert_skeleton(&mut self.input.textarea);
        InsertOutcome::Stay
    }

    /// The key after `Ctrl+T` picks the table edit.
    fn table_chord_key(&mut self, key: KeyEvent) -> InsertOutcome {
        let refused = table_edit::chord_op(key)
            .and_then(|op| table_edit::run_op(&mut self.input.textarea, op));
        InsertOutcome::StayWithStatus(refused)
    }

    /// The key after `Ctrl+G` picks the alert kind.
    fn alert_chord_key(&mut self, key: KeyEvent) -> InsertOutcome {
        let refused = alert_edit::chord_kind(key).and_then(|kind| {
            grouped(&mut self.input.textarea, None, |ta| {
                alert_edit::set(ta, kind)
            })
        });
        InsertOutcome::StayWithStatus(refused)
    }

    /// Enter: next table row, else continue (or end) a list item or quote.
    fn enter(&mut self) {
        let ta = &mut self.input.textarea;
        if !table_edit::enter(ta) {
            grouped(ta, None, handle_enter_in_list);
        }
    }

    /// Tab / Shift+Tab (`back`): a selection outside a table shifts its lines;
    /// else the cursor walks table cells, or the list item or quote nests /
    /// unnests. A plain Tab anywhere else inserts spaces.
    fn tab(&mut self, key: KeyEvent, back: bool) {
        let ta = &mut self.input.textarea;
        if !table_edit::in_table(ta) && grouped(ta, None, |ta| shift_selection(ta, !back)) {
            return;
        }
        if table_edit::tab(ta, back) {
            return;
        }
        if back {
            grouped(ta, None, handle_shift_tab_unnest);
        } else if !grouped(ta, None, handle_tab_nest) {
            ta.input(key);
        }
    }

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

/// After an edit that can add or remove lines: renumber lists and reflow the
/// table at the cursor.
fn renumber_and_reflow(ta: &mut TextArea<'static>) {
    renumber_all(ta);
    table_edit::reformat_at_cursor(ta);
}

fn wrap_selection_or_insert(textarea: &mut TextArea<'static>, prefix: &str, suffix: &str) {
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

fn insert_at_line_start(textarea: &mut TextArea<'static>, prefix: &str) {
    textarea.move_cursor(CursorMove::Head);
    textarea.insert_str(prefix);
}
