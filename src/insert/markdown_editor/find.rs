//! In-editor Find and Find & Replace for [`MarkdownEditor`]: the bar's state
//! ([`FindState`]) and the editor's keys while the bar is open.
//!
//! Uses `tui-textarea-2`'s built-in `search` feature for match highlighting
//! across soft-wrapped lines and hanging indents, while owning match scanning,
//! match counting, Tab-focusable option/action chips, and undo-grouped
//! replacements here.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use regex::Regex;
use tui_textarea::TextArea;

use super::MarkdownEditor;
use super::lists::renumber_all;
use super::normalize::fenced_rows;
use crate::insert::InsertOutcome;
use crate::insert::line_input::{LineInput, LineKey, has_ctrl_or_cmd};
use crate::insert::table_edit::{self, grouped};
use crate::insert::text_area_input::jump;
use crate::tabs;

/// Which element inside the Find / Find & Replace bar currently has keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindFocus {
    Query,
    Replace,
    ReplaceOne,
    ReplaceAll,
    CaseSensitive,
    Regex,
}

/// Byte span of a single match on a logical line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchSpan {
    pub row: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Persistent search preferences remembered across bar open/close within an
/// editor session (so `F3` / `Shift+F3` and reopening `Ctrl+F` reuse them).
#[derive(Debug, Clone)]
pub struct FindHistory {
    pub query: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
}

impl Default for FindHistory {
    fn default() -> Self {
        Self {
            query: String::new(),
            replace: String::new(),
            case_sensitive: false,
            // Regex search is the default (ADR-0025).
            use_regex: true,
        }
    }
}

impl FindHistory {
    /// Take over the bar's current query, replacement and options.
    fn remember(&mut self, find: &FindState) {
        self.query.clone_from(&find.query.buffer);
        self.replace.clone_from(&find.replace.buffer);
        self.case_sensitive = find.case_sensitive;
        self.use_regex = find.use_regex;
    }
}

/// Active Find / Find & Replace bar state owned by [`super::MarkdownEditor`].
pub struct FindState {
    pub query: LineInput,
    pub replace: LineInput,
    pub replace_mode: bool,
    pub focus: FindFocus,
    pub case_sensitive: bool,
    pub use_regex: bool,
    /// Cursor `(row, char_col)` used as the starting anchor when refreshing matches.
    pub anchor: (usize, usize),
    pub matches: Vec<MatchSpan>,
    pub current: Option<usize>,
    pub regex_error: bool,
}

impl FindState {
    pub fn open(
        initial_query: &str,
        initial_replace: &str,
        replace_mode: bool,
        focus_replace: bool,
        case_sensitive: bool,
        use_regex: bool,
        anchor: (usize, usize),
    ) -> Self {
        let focus = if replace_mode && focus_replace && !initial_query.is_empty() {
            FindFocus::Replace
        } else {
            FindFocus::Query
        };
        Self {
            query: LineInput::with_initial(initial_query),
            replace: LineInput::with_initial(initial_replace),
            replace_mode,
            focus,
            case_sensitive,
            use_regex,
            anchor,
            matches: Vec::new(),
            current: None,
            regex_error: false,
        }
    }

    /// The elements Tab cycles through (the replace ones only in Find & Replace).
    fn tab_order(&self) -> &'static [FindFocus] {
        if self.replace_mode {
            &[
                FindFocus::Query,
                FindFocus::Replace,
                FindFocus::ReplaceOne,
                FindFocus::ReplaceAll,
                FindFocus::CaseSensitive,
                FindFocus::Regex,
            ]
        } else {
            &[FindFocus::Query, FindFocus::CaseSensitive, FindFocus::Regex]
        }
    }

    pub fn focus_next(&mut self) {
        let order = self.tab_order();
        let idx = order.iter().position(|&f| f == self.focus).unwrap_or(0);
        self.focus = order[(idx + 1) % order.len()];
    }

    pub fn focus_prev(&mut self) {
        let order = self.tab_order();
        let idx = order.iter().position(|&f| f == self.focus).unwrap_or(0);
        self.focus = order[(idx + order.len() - 1) % order.len()];
    }

    /// Build the regex pattern string for the current query + toggles.
    fn pattern_string(&self) -> Option<String> {
        build_pattern(&self.query.buffer, self.case_sensitive, self.use_regex)
    }

    /// The compiled pattern; `None` for an empty query or an invalid regex.
    fn regex(&self) -> Option<Regex> {
        Regex::new(&self.pattern_string()?).ok()
    }

    fn toggle_case_sensitive(&mut self, ta: &mut TextArea<'static>) {
        self.case_sensitive = !self.case_sensitive;
        self.refresh(ta);
    }

    fn toggle_regex(&mut self, ta: &mut TextArea<'static>) {
        self.use_regex = !self.use_regex;
        self.refresh(ta);
    }

    /// Recompile the pattern, update textarea highlights, recompute all matches,
    /// and jump to the first match at or after `self.anchor` (wrapping around).
    pub fn refresh(&mut self, ta: &mut TextArea<'static>) {
        let Some(pattern) = self.pattern_string() else {
            self.clear_matches(ta, false);
            return;
        };
        let Ok(re) = Regex::new(&pattern) else {
            self.clear_matches(ta, true);
            return;
        };

        self.regex_error = false;
        let _ = ta.set_search_pattern(&pattern);
        self.matches = collect_matches(ta.lines(), &re);

        if self.matches.is_empty() {
            self.current = None;
            return;
        }

        let (ar, ac) = self.anchor;
        let anchor_byte = ta.lines().get(ar).map(|l| char_to_byte(l, ac)).unwrap_or(0);
        let idx = self
            .matches
            .iter()
            .position(|m| (m.row, m.start_byte) >= (ar, anchor_byte))
            .unwrap_or(0);
        self.current = Some(idx);
        jump_to_match(ta, self.matches[idx]);
    }

    /// No matches (`regex_error`: because the regex does not compile).
    fn clear_matches(&mut self, ta: &mut TextArea<'static>, regex_error: bool) {
        let _ = ta.set_search_pattern("");
        self.matches.clear();
        self.current = None;
        self.regex_error = regex_error;
    }

    /// Jump to the next match (wrapping around). Returns whether a match exists.
    pub fn next_match(&mut self, ta: &mut TextArea<'static>) -> bool {
        let count = self.matches.len();
        if count == 0 {
            return false;
        }
        let next = self.current.map_or(0, |i| (i + 1) % count);
        self.go_to_match(ta, next);
        true
    }

    /// Jump to the previous match (wrapping around). Returns whether a match exists.
    pub fn prev_match(&mut self, ta: &mut TextArea<'static>) -> bool {
        let count = self.matches.len();
        if count == 0 {
            return false;
        }
        let prev = self.current.map_or(count - 1, |i| (i + count - 1) % count);
        self.go_to_match(ta, prev);
        true
    }

    /// Make match `idx` the current one; the next refresh searches on from it.
    fn go_to_match(&mut self, ta: &mut TextArea<'static>, idx: usize) {
        self.current = Some(idx);
        jump_to_match(ta, self.matches[idx]);
        self.anchor = ta.cursor();
    }

    /// Replace the currently focused match as one undo step, then advance to
    /// the next match. Returns `true` if a replacement was made.
    pub fn replace_current(&mut self, ta: &mut TextArea<'static>, paste_mode: bool) -> bool {
        let Some(idx) = self.current else {
            return false;
        };
        let Some(&span) = self.matches.get(idx) else {
            return false;
        };
        let Some(re) = self.regex() else {
            return false;
        };
        let Some(line) = ta.lines().get(span.row) else {
            return false;
        };
        let replacement = expand_replacement(&re, line, span, &self.replace.buffer, self.use_regex);
        // Tabs in the replacement expand from the column it lands at.
        let replacement = tabs::expand_from(&replacement, tabs::columns(&line[..span.start_byte]));
        let deletes_nothing = span.start_byte == span.end_byte;

        grouped(ta, None, |ta| {
            splice(ta, span, &replacement);
            if !paste_mode {
                table_edit::reformat_at_cursor(ta);
                renumber_all(ta);
            }
        });

        // Anchor immediately after the inserted replacement so self-matching
        // replacements (e.g. "a" -> "aa") advance instead of re-matching; an
        // empty match replaced by nothing steps over it.
        let (cr, cc) = ta.cursor();
        let next_col = if deletes_nothing && replacement.is_empty() {
            cc.saturating_add(1)
        } else {
            cc
        };
        self.anchor = (cr, next_col);
        self.refresh(ta);
        true
    }

    /// Replace every match in the document as one single undo step.
    /// Returns the number of occurrences replaced.
    pub fn replace_all(&mut self, ta: &mut TextArea<'static>, paste_mode: bool) -> usize {
        if self.matches.is_empty() {
            return 0;
        }
        let Some(re) = self.regex() else {
            return 0;
        };

        let lines = ta.lines();
        let edits: Vec<(MatchSpan, String)> = self
            .matches
            .iter()
            .filter_map(|&span| {
                let line = lines.get(span.row)?;
                let rep = expand_replacement(&re, line, span, &self.replace.buffer, self.use_regex);
                Some((span, rep))
            })
            .collect();
        let count = edits.len();
        if count == 0 {
            return 0;
        }
        let edits = expand_tabs_where_placed(lines, edits);

        grouped(ta, None, |ta| {
            // Apply in reverse order (bottom-to-top, right-to-left) so earlier
            // coordinates never shift and self-matching replacements cannot loop.
            for (span, replacement) in edits.into_iter().rev() {
                splice(ta, span, &replacement);
            }
            if !paste_mode {
                let fenced = fenced_rows(ta.lines());
                table_edit::reformat_all(ta, &fenced);
                renumber_all(ta);
            }
        });

        self.anchor = ta.cursor();
        self.refresh(ta);
        count
    }

    /// Status text shown right-aligned on the Find row: `1/3`, `0/0`, `invalid`, or empty.
    pub fn status_label(&self) -> Option<String> {
        if self.query.buffer.is_empty() {
            return None;
        }
        if self.regex_error {
            return Some("invalid".into());
        }
        let total = self.matches.len();
        if total == 0 {
            Some("0/0".into())
        } else {
            let cur = self.current.map(|i| i + 1).unwrap_or(0);
            Some(format!("{cur}/{total}"))
        }
    }
}

/// Build a regex pattern string from a raw query and flags.
fn build_pattern(query: &str, case_sensitive: bool, use_regex: bool) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let body = if use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    if case_sensitive {
        Some(body)
    } else {
        Some(format!("(?i){body}"))
    }
}

/// Repeat the last search (used by `F3` / `Shift+F3` when the Find bar is closed).
/// Moves the cursor to the next (or previous) match and returns `true` if found.
pub fn repeat_search(ta: &mut TextArea<'static>, history: &FindHistory, forward: bool) -> bool {
    let Some(pattern) = build_pattern(&history.query, history.case_sensitive, history.use_regex)
    else {
        return false;
    };
    let Ok(re) = Regex::new(&pattern) else {
        return false;
    };
    let matches = collect_matches(ta.lines(), &re);
    let (cr, cc) = ta.cursor();
    let cur_byte = ta.lines().get(cr).map(|l| char_to_byte(l, cc)).unwrap_or(0);

    let target = if forward {
        matches
            .iter()
            .find(|m| (m.row, m.start_byte) > (cr, cur_byte))
            .or_else(|| matches.first())
    } else {
        matches
            .iter()
            .rev()
            .find(|m| (m.row, m.start_byte) < (cr, cur_byte))
            .or_else(|| matches.last())
    };

    let Some(&span) = target else {
        return false;
    };
    jump_to_match(ta, span);
    true
}

/// Extract the current single-line selection text, if any, to pre-fill Find.
fn selected_single_line(ta: &TextArea<'static>) -> Option<String> {
    let ((r1, c1), (r2, c2)) = ta.selection_range()?;
    if r1 != r2 || c1 == c2 {
        return None;
    }
    let line = ta.lines().get(r1)?;
    let start = char_to_byte(line, c1);
    let end = char_to_byte(line, c2);
    Some(line[start..end].to_string())
}

fn collect_matches(lines: &[String], re: &Regex) -> Vec<MatchSpan> {
    lines
        .iter()
        .enumerate()
        .flat_map(|(row, line)| {
            re.find_iter(line).map(move |m| MatchSpan {
                row,
                start_byte: m.start(),
                end_byte: m.end(),
            })
        })
        .collect()
}

fn expand_replacement(
    re: &Regex,
    line: &str,
    span: MatchSpan,
    template: &str,
    use_regex: bool,
) -> String {
    if !use_regex {
        return template.to_string();
    }
    if let Some(caps) = re.captures_at(line, span.start_byte) {
        let mut out = String::new();
        caps.expand(template, &mut out);
        out
    } else {
        template.to_string()
    }
}

/// Tabs in each replacement expanded at the column it will land at, i.e.
/// behind the replacements left of it on its row (`edits` in document order).
fn expand_tabs_where_placed(
    lines: &[String],
    edits: Vec<(MatchSpan, String)>,
) -> Vec<(MatchSpan, String)> {
    let mut row = usize::MAX;
    // On `row`: where the previous match ended, and the column its replacement ends at.
    let (mut prev_end_byte, mut col) = (0, 0);
    edits
        .into_iter()
        .map(|(span, replacement)| {
            if span.row != row {
                (row, prev_end_byte, col) = (span.row, 0, 0);
            }
            col += tabs::columns(&lines[row][prev_end_byte..span.start_byte]);
            let replacement = tabs::expand_from(&replacement, col);
            col += tabs::columns(&replacement);
            prev_end_byte = span.end_byte;
            (span, replacement)
        })
        .collect()
}

/// Replaces the matched text with `replacement`, leaving the cursor behind it.
fn splice(ta: &mut TextArea<'static>, span: MatchSpan, replacement: &str) {
    jump_to_match(ta, span);
    let matched = &ta.lines()[span.row][span.start_byte..span.end_byte];
    let del_chars = matched.chars().count();
    if del_chars > 0 {
        ta.delete_str(del_chars);
    }
    if !replacement.is_empty() {
        ta.insert_str(replacement);
    }
}

fn jump_to_match(ta: &mut TextArea<'static>, span: MatchSpan) {
    let start_char = ta
        .lines()
        .get(span.row)
        .map(|l| l[..span.start_byte].chars().count())
        .unwrap_or(0);
    ta.cancel_selection();
    jump(ta, span.row, start_char);
}

fn char_to_byte(line: &str, char_col: usize) -> usize {
    line.char_indices()
        .nth(char_col)
        .map(|(b, _)| b)
        .unwrap_or(line.len())
}

// ── The editor while the bar is open ─────────────────────────────────

impl MarkdownEditor {
    /// `Ctrl+F` / `Ctrl+R`: open the bar, or refocus it when it is open. A
    /// single-line selection becomes the query (escaped in regex mode), else
    /// the last query comes back.
    pub(super) fn open_find(&mut self, replace_mode: bool) {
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

        let ta = &self.input.textarea;
        let selected = selected_single_line(ta);
        let anchor = match (&selected, ta.selection_range()) {
            (Some(_), Some((start, _))) => start,
            _ => ta.cursor(),
        };
        let history = &self.find_history;
        let (initial_query, focus_replace) = match selected {
            Some(text) if history.use_regex => (regex::escape(&text), replace_mode),
            Some(text) => (text, replace_mode),
            None => (history.query.clone(), false),
        };
        let mut state = FindState::open(
            &initial_query,
            &history.replace,
            replace_mode,
            focus_replace,
            history.case_sensitive,
            history.use_regex,
            anchor,
        );
        state.refresh(&mut self.input.textarea);
        self.find_history.query = state.query.buffer.clone();
        self.find = Some(state);
    }

    /// Close the bar, remembering its query and options; the cursor stays on
    /// the match.
    fn close_find(&mut self) {
        if let Some(f) = self.find.take() {
            self.find_history.remember(&f);
            let _ = self.input.textarea.set_search_pattern("");
        }
    }

    fn sync_find_history(&mut self) {
        if let Some(f) = self.find.as_ref() {
            self.find_history.remember(f);
        }
    }

    /// Run `op` on the open bar and the text (nothing when the bar is closed).
    pub(super) fn with_find<R>(
        &mut self,
        op: impl FnOnce(&mut FindState, &mut TextArea<'static>) -> R,
    ) -> Option<R> {
        let find = self.find.as_mut()?;
        Some(op(find, &mut self.input.textarea))
    }

    /// A paste goes into the focused input; its line breaks become spaces.
    pub(super) fn paste_into_find(&mut self, text: &str) {
        let single_line = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
        if single_line.is_empty() {
            return;
        }
        let Some(f) = self.find.as_mut() else {
            return;
        };
        let focus = f.focus;
        let input = match focus {
            FindFocus::Query => &mut f.query,
            FindFocus::Replace => &mut f.replace,
            _ => return,
        };
        input.buffer.insert_str(input.cursor, &single_line);
        input.cursor += single_line.len();
        if focus == FindFocus::Query {
            self.with_find(FindState::refresh);
        }
        self.sync_find_history();
    }

    /// A key while the bar is open: shortcuts first, then the focused element.
    pub(super) fn handle_find_key(&mut self, key: KeyEvent) -> InsertOutcome {
        let ctrl = has_ctrl_or_cmd(key.modifiers);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => self.close_find(),
            KeyCode::F(1) => return InsertOutcome::Help,
            KeyCode::Char('h' | '?' | '/') if ctrl => return InsertOutcome::Help,
            KeyCode::Char('s') if ctrl => {
                self.close_find();
                return self.save();
            }
            KeyCode::Char('q') if ctrl => {
                self.close_find();
                return self.save_and_close();
            }
            KeyCode::Char('f') if ctrl => self.open_find(false),
            KeyCode::Char('r') if ctrl => self.open_find(true),
            KeyCode::Char('z') if ctrl && shift => self.redo(),
            KeyCode::Char('z') if ctrl => self.undo(),
            KeyCode::Char('y') if ctrl => self.redo(),
            KeyCode::Tab if !shift => {
                self.with_find(|f, _| f.focus_next());
            }
            KeyCode::BackTab | KeyCode::Tab => {
                self.with_find(|f, _| f.focus_prev());
            }
            KeyCode::F(3) if shift => self.prev_match(),
            KeyCode::F(3) | KeyCode::Down => self.next_match(),
            KeyCode::Up => self.prev_match(),
            KeyCode::Enter if shift => self.prev_match(),
            KeyCode::Char('c' | 'C') if alt => self.toggle_case_sensitive(),
            KeyCode::F(4) => self.toggle_case_sensitive(),
            KeyCode::Char('x' | 'X') if alt => self.toggle_regex(),
            KeyCode::F(5) => self.toggle_regex(),
            KeyCode::Char('a' | 'A') if alt => return self.run_replace_all(),
            KeyCode::Char('g') if ctrl => return self.run_replace_all(),
            _ => return self.find_focus_key(key),
        }
        InsertOutcome::Stay
    }

    /// A key for the focused element: the inputs edit their text (`Enter`:
    /// next match / replace it), the chips activate on `Enter` / `Space`.
    fn find_focus_key(&mut self, key: KeyEvent) -> InsertOutcome {
        let Some(f) = self.find.as_mut() else {
            return InsertOutcome::Stay;
        };
        let activate = matches!(key.code, KeyCode::Enter | KeyCode::Char(' '));
        match f.focus {
            FindFocus::Query => match f.query.handle_key(key) {
                LineKey::Edited => {
                    self.with_find(FindState::refresh);
                    self.sync_find_history();
                }
                LineKey::Confirm => self.next_match(),
                LineKey::Cancel => self.close_find(),
                LineKey::Ignored => {}
            },
            FindFocus::Replace => match f.replace.handle_key(key) {
                LineKey::Edited => self.sync_find_history(),
                LineKey::Confirm => self.replace_current(),
                LineKey::Cancel => self.close_find(),
                LineKey::Ignored => {}
            },
            FindFocus::ReplaceOne if activate => self.replace_current(),
            FindFocus::ReplaceAll if activate => return self.run_replace_all(),
            FindFocus::CaseSensitive if activate => self.toggle_case_sensitive(),
            FindFocus::Regex if activate => self.toggle_regex(),
            _ => {}
        }
        InsertOutcome::Stay
    }

    fn next_match(&mut self) {
        self.with_find(FindState::next_match);
    }

    fn prev_match(&mut self) {
        self.with_find(FindState::prev_match);
    }

    fn toggle_case_sensitive(&mut self) {
        self.with_find(FindState::toggle_case_sensitive);
        self.sync_find_history();
    }

    fn toggle_regex(&mut self) {
        self.with_find(FindState::toggle_regex);
        self.sync_find_history();
    }

    fn replace_current(&mut self) {
        let paste_mode = self.paste_mode;
        self.with_find(|f, ta| f.replace_current(ta, paste_mode));
    }

    /// Replace All (Find & Replace only), reporting the count.
    fn run_replace_all(&mut self) -> InsertOutcome {
        let paste_mode = self.paste_mode;
        let Some(f) = self.find.as_mut() else {
            return InsertOutcome::Stay;
        };
        if !f.replace_mode {
            return InsertOutcome::Stay;
        }
        let msg = match f.replace_all(&mut self.input.textarea, paste_mode) {
            0 => "No matches to replace".into(),
            1 => "Replaced 1 occurrence".into(),
            n => format!("Replaced {n} occurrences"),
        };
        InsertOutcome::StayWithStatus(Some(msg))
    }
}
