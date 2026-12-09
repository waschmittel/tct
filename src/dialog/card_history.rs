//! History viewer for the currently selected card: a summary list on the
//! left, the diff of the selected entry's field on the right. Entries can be
//! deleted (after confirmation).

use std::cell::Cell;

use chrono::{DateTime, Local, Utc};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use super::{Dialog, DialogHelp, DialogOutcome, common};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::card::{Card, HistoryField};
use crate::text_diff::{DiffKind, diff_lines_collapsed};
use crate::text_units::{DisplayCol, truncate};

/// `YYYY-MM-DD HH:MM`, see `short_stamp`.
const STAMP_WIDTH: u16 = 16;
/// Narrowest master column: selection marker, stamp, a space, the border.
const SUMMARY_MIN_WIDTH: u16 = 2 + STAMP_WIDTH + 1 + 1;
/// The popup grows with the terminal up to this many columns.
const MAX_WIDTH: u16 = 200;
/// Card titles longer than this are cut short in the popup title.
const TITLE_MAX_WIDTH: DisplayCol = DisplayCol::new(40);
/// Lines PgUp / PgDn scroll the detail pane by.
const PAGE_STEP: u16 = 5;

#[derive(Default)]
pub struct CardHistory {
    /// Row in display order: 0 is the newest entry, the last row is the
    /// synthetic "Created" row.
    selected: usize,
    detail_scroll: u16,
    confirming_delete: bool,
    /// Largest useful `detail_scroll`, reported by the last render (only it
    /// knows the pane size); `None` until then.
    detail_max_scroll: Cell<Option<u16>>,
}

/// What a summary row stands for: a history entry, or the card's creation.
struct RowView<'a> {
    at: DateTime<Utc>,
    action: &'a str,
    field: HistoryField,
    old: Option<&'a str>,
    new: Option<&'a str>,
}

impl<'a> RowView<'a> {
    fn of(card: &'a Card, row: usize) -> Self {
        match history_index(card, row) {
            Some(i) => {
                let entry = &card.history[i];
                Self {
                    at: entry.at,
                    action: &entry.action,
                    field: entry.field,
                    old: entry.old.as_deref(),
                    new: entry.new.as_deref(),
                }
            }
            None => Self {
                at: card.created_at,
                action: "Created",
                field: HistoryField::General,
                old: None,
                new: None,
            },
        }
    }
}

/// Index into `card.history` (oldest first) for display `row` (newest
/// first); `None` on the "Created" row.
fn history_index(card: &Card, row: usize) -> Option<usize> {
    card.history.len().checked_sub(row + 1)
}

fn row_count(card: &Card) -> usize {
    card.history.len() + 1
}

impl CardHistory {
    pub fn new() -> Self {
        Self::default()
    }

    fn select(&mut self, row: usize) {
        self.selected = row;
        self.detail_scroll = 0;
        self.detail_max_scroll.set(None);
    }

    /// `detail_scroll` within the last rendered maximum (it can lie beyond
    /// it, e.g. after a resize), and that maximum.
    fn clamped_detail_scroll(&self) -> (u16, u16) {
        let max = self.detail_max_scroll.get().unwrap_or(u16::MAX);
        (self.detail_scroll.min(max), max)
    }

    /// The key answering "Delete this entry?": only `y` deletes.
    fn answer_delete(&mut self, key: KeyEvent, card: &Card) -> DialogOutcome {
        self.confirming_delete = false;
        if !matches!(key.code, KeyCode::Char('y' | 'Y')) {
            return DialogOutcome::stay();
        }
        let Some(index) = history_index(card, self.selected) else {
            return DialogOutcome::stay();
        };
        // The selection stays on its row: once the entry is gone, that is the
        // next older one (or "Created"); if the delete fails, the same one.
        self.detail_scroll = 0;
        DialogOutcome::apply(Command::DeleteHistoryEntry {
            card_id: card.id.clone(),
            index,
        })
    }

    fn render_summary(&self, frame: &mut Frame, area: Rect, card: &Card, accent: Color) {
        let block = Block::default().borders(Borders::RIGHT);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let rows = inner.height as usize;
        let offset = (self.selected + 1).saturating_sub(rows);
        let text_width = DisplayCol::from(inner.width).saturating_sub(DisplayCol::new(2));

        let lines: Vec<Line> = (0..row_count(card))
            .skip(offset)
            .take(rows)
            .map(|row| {
                let view = RowView::of(card, row);
                let selected = row == self.selected;
                let style = if selected {
                    common::selected_style(accent)
                } else {
                    Style::default()
                };
                let text = truncate(
                    &format!("{} {}", short_stamp(view.at), view.action),
                    text_width,
                )
                .into_owned();
                Line::from(Span::styled(
                    format!("{}{text}", common::row_marker(selected)),
                    style,
                ))
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn render_detail(&self, frame: &mut Frame, area: Rect, card: &Card) {
        // One column of space after the summary's border.
        let area = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(1),
            ..area
        };
        let [body, footer] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

        let detail = Paragraph::new(detail_lines(&RowView::of(card, self.selected)))
            .wrap(Wrap { trim: false });
        // Counted by the same word wrap that draws it.
        let total_lines = u16::try_from(detail.line_count(body.width)).unwrap_or(u16::MAX);
        let max_scroll = total_lines.saturating_sub(body.height);
        self.detail_max_scroll.set(Some(max_scroll));

        let scroll = self.detail_scroll.min(max_scroll);
        frame.render_widget(detail.scroll((scroll, 0)), body);

        if self.confirming_delete {
            frame.render_widget(Paragraph::new(delete_prompt()), footer);
        }
    }
}

impl Dialog for CardHistory {
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, accent: Color) {
        let Some(card) = board.and_then(|b| b.current_card()) else {
            return;
        };

        // Margins: 12 columns per side on wide terminals (2 on small ones);
        // 8 rows in total on terminals over 40 rows high, 4 otherwise.
        let width = (area.width.saturating_sub(24))
            .max(110u16.min(area.width.saturating_sub(4)))
            .clamp(40, MAX_WIDTH);
        let row_margin = if area.height > 40 { 8 } else { 4 };
        let height = area.height.saturating_sub(row_margin).max(8);
        let block = Block::bordered()
            .title(format!(
                " History — {} ",
                truncate(&card.title, TITLE_MAX_WIDTH)
            ))
            .border_style(Style::default().fg(accent));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        let summary_width = (inner.width * 9 / 20)
            .max(SUMMARY_MIN_WIDTH)
            .min(inner.width / 2);
        let [left, right] =
            Layout::horizontal([Constraint::Length(summary_width), Constraint::Min(1)])
                .areas(inner);

        self.render_summary(frame, left, card, accent);
        self.render_detail(frame, right, card);
    }

    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome {
        let Some(card) = board.and_then(|b| b.current_card()) else {
            return DialogOutcome::close();
        };
        if self.confirming_delete {
            return self.answer_delete(key, card);
        }

        let last = row_count(card) - 1;
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.select((self.selected + 1).min(last)),
            KeyCode::Up | KeyCode::Char('k') => self.select(self.selected.saturating_sub(1)),
            KeyCode::Home | KeyCode::Char('g') => self.select(0),
            KeyCode::End | KeyCode::Char('G') => self.select(last),
            KeyCode::PageDown => {
                let (current, max) = self.clamped_detail_scroll();
                self.detail_scroll = current.saturating_add(PAGE_STEP).min(max);
            }
            KeyCode::PageUp => {
                let (current, _) = self.clamped_detail_scroll();
                self.detail_scroll = current.saturating_sub(PAGE_STEP);
            }
            KeyCode::Char('x' | 'd') | KeyCode::Delete => {
                // The "Created" row is not an entry and cannot go.
                if history_index(card, self.selected).is_some() {
                    self.confirming_delete = true;
                }
            }
            KeyCode::Char('?') => return DialogOutcome::help(),
            KeyCode::Esc | KeyCode::Char('q' | 'h') => return DialogOutcome::close(),
            _ => {}
        }
        DialogOutcome::stay()
    }

    fn help(&self) -> Option<DialogHelp> {
        Some(DialogHelp {
            title: " Help — Card History ",
            rows: vec![
                ("↑ / ↓ / j / k", "select entry"),
                ("g / home", "newest entry"),
                ("G / end", "oldest entry"),
                ("pgup / pgdn", "scroll the detail pane"),
                ("x / d / del", "delete entry (asks to confirm)"),
                ("esc / q / h", "close"),
            ],
        })
    }
}

/// The detail pane: when, which field, what action, then the diff.
fn detail_lines(view: &RowView) -> Vec<Line<'static>> {
    let dim = Style::default().fg(Color::DarkGray);
    let at = view.at.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S");
    let mut lines = vec![
        Line::from(vec![
            Span::styled("At      ", dim),
            Span::raw(at.to_string()),
        ]),
        Line::from(vec![
            Span::styled("Field   ", dim),
            Span::raw(view.field.label()),
        ]),
        Line::from(vec![
            Span::styled("Action  ", dim),
            Span::raw(view.action.to_string()),
        ]),
        Line::raw(""),
    ];

    if view.old.is_none() && view.new.is_none() {
        lines.push(Line::from(Span::styled("No field values recorded.", dim)));
        return lines;
    }
    for (kind, text) in diff_lines_collapsed(view.old.unwrap_or(""), view.new.unwrap_or("")) {
        let (prefix, style) = match kind {
            DiffKind::Same => ("  ", dim),
            DiffKind::Added => ("+ ", Style::default().fg(Color::Green)),
            DiffKind::Removed => ("- ", Style::default().fg(Color::Red)),
        };
        lines.push(Line::from(Span::styled(format!("{prefix}{text}"), style)));
    }
    lines
}

fn delete_prompt() -> Line<'static> {
    Line::from(vec![
        Span::styled("Delete this entry? ", Style::default().fg(Color::Red)),
        Span::styled(" y ", Style::default().fg(Color::Black).bg(Color::Red)),
        Span::raw(" Yes  "),
        Span::styled(" n ", Style::default().fg(Color::Black).bg(Color::Green)),
        Span::raw(" No"),
    ])
}

fn short_stamp(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::LoadedBoard;
    use crossterm::event::KeyModifiers;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::empty())
    }

    /// Runs `f` on a stored board whose only card ("Task") got `log`'s history.
    fn with_card_history(log: impl FnOnce(&mut Card), f: impl FnOnce(&LoadedBoard)) {
        crate::test_support::with_temp_dir(|| {
            let mut meta = crate::model::board::BoardMeta::new("Test".into());
            let list = crate::test_support::add_list(&mut meta, "L");
            let mut card = Card::new("Task".into());
            log(&mut card);
            crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));
            let editor = crate::board_editor::BoardEditor::load(&meta.id).unwrap();
            f(editor.board());
        });
    }

    /// A card with one description edit from `old` to `new`.
    fn with_description_change(old: String, new: String, f: impl FnOnce(&LoadedBoard)) {
        with_card_history(
            |card| {
                card.log_change(
                    HistoryField::Description,
                    "Edit description",
                    Some(old),
                    Some(new),
                )
            },
            f,
        );
    }

    /// `"{prefix} 1\n…\n{prefix} {n}"`.
    fn numbered_lines(prefix: &str, n: usize) -> String {
        (1..=n)
            .map(|i| format!("{prefix} {i}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A card with a title edit, then a label added (the newest entry).
    fn with_history_board(f: impl FnOnce(&LoadedBoard)) {
        with_card_history(
            |card| {
                card.log_change(
                    HistoryField::Title,
                    "Edited title",
                    Some("old".into()),
                    Some("new".into()),
                );
                card.log_change(
                    HistoryField::Labels,
                    "Added label 'foo'",
                    Some("".into()),
                    Some("foo".into()),
                );
            },
            f,
        );
    }

    fn render_text(dialog: &CardHistory, board: &LoadedBoard) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 34)).unwrap();
        terminal
            .draw(|f| dialog.render(f, f.area(), Some(board), Color::Cyan))
            .unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn a_long_title_is_cut_by_columns() {
        let title = "日本語".repeat(10); // 30 chars, 60 columns
        with_card_history(
            |card| card.title = title.clone(),
            |board| {
                let text = render_text(&CardHistory::new(), board);
                let top = text.lines().find(|l| l.contains("History")).unwrap();
                // 19 wide chars and `…` fill 39 of the 40 columns.
                let wide = top.chars().filter(|c| "日本語".contains(*c)).count();
                assert_eq!(wide, 19, "{top}");
                assert!(top.contains('…'), "{top}");
            },
        );
    }

    #[test]
    fn navigation_moves_selection_and_clamps() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            for _ in 0..3 {
                d.handle_key(key(KeyCode::Down), Some(board));
            }
            assert_eq!(d.selected, 2);
            d.handle_key(key(KeyCode::Char('g')), Some(board));
            assert_eq!(d.selected, 0);
        });
    }

    #[test]
    fn detail_pane_shows_diff_of_selected_entry() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            let text = render_text(&d, board);
            assert!(text.contains("+ foo"), "{text}");
            d.handle_key(key(KeyCode::Down), Some(board));
            let text = render_text(&d, board);
            assert!(text.contains("- old") && text.contains("+ new"), "{text}");
        });
    }

    #[test]
    fn detail_pane_collapses_long_unchanged_content() {
        let old = "line1\nline2\nline3\nline4\nline5\nold_mid\nline6\nline7\nline8\nline9\nline10";
        let new = "line1\nline2\nline3\nline4\nline5\nnew_mid\nline6\nline7\nline8\nline9\nline10";
        with_description_change(old.into(), new.into(), |board| {
            let d = CardHistory::new();
            let text = render_text(&d, board);

            assert!(
                text.contains("  line1"),
                "missing first line of start run: {text}"
            );
            assert!(
                text.contains("  line5"),
                "missing last line of start run: {text}"
            );
            assert!(text.contains("- old_mid"), "missing removed line: {text}");
            assert!(text.contains("+ new_mid"), "missing added line: {text}");
            assert!(
                text.contains("  line6"),
                "missing first line of end run: {text}"
            );
            assert!(
                text.contains("  line10"),
                "missing last line of end run: {text}"
            );
            assert!(text.contains("  ..."), "missing collapsed ellipsis: {text}");

            // The intermediate collapsed lines must not appear.
            assert!(
                !text.contains("line2"),
                "line2 should have been collapsed: {text}"
            );
            assert!(
                !text.contains("line3"),
                "line3 should have been collapsed: {text}"
            );
            assert!(
                !text.contains("line4"),
                "line4 should have been collapsed: {text}"
            );
            assert!(
                !text.contains("line7"),
                "line7 should have been collapsed: {text}"
            );
            assert!(
                !text.contains("line8"),
                "line8 should have been collapsed: {text}"
            );
            assert!(
                !text.contains("line9"),
                "line9 should have been collapsed: {text}"
            );
        });
    }

    #[test]
    fn delete_needs_confirmation_and_targets_selected_entry() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::Down), Some(board));
            let out = d.handle_key(key(KeyCode::Char('x')), Some(board));
            assert!(out.apply.is_none());
            let out = d.handle_key(key(KeyCode::Char('n')), Some(board));
            assert!(out.apply.is_none());
            d.handle_key(key(KeyCode::Char('x')), Some(board));
            let out = d.handle_key(key(KeyCode::Char('y')), Some(board));
            assert!(matches!(
                out.apply,
                Some(Command::DeleteHistoryEntry { index: 0, .. })
            ));
        });
    }

    #[test]
    fn created_row_cannot_be_deleted() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::Char('G')), Some(board));
            d.handle_key(key(KeyCode::Char('x')), Some(board));
            let out = d.handle_key(key(KeyCode::Char('y')), Some(board));
            assert!(out.apply.is_none());
        });
    }

    #[test]
    fn created_row_shows_no_recorded_values() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::Char('G')), Some(board));
            let text = render_text(&d, board);
            assert!(text.contains("No field values recorded."), "{text}");
            assert!(text.contains("Created"), "{text}");
        });
    }

    #[test]
    fn summary_lists_every_action_newest_first() {
        with_history_board(|board| {
            let text = render_text(&CardHistory::new(), board);
            let labels = text.find("Added label 'foo'").expect("label row");
            let title = text.find("Edited title").expect("title row");
            assert!(labels < title, "{text}");
        });
    }

    #[test]
    fn page_keys_scroll_detail_and_selection_resets_it() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::PageDown), Some(board));
            assert_eq!(d.detail_scroll, 5);
            d.handle_key(key(KeyCode::PageUp), Some(board));
            assert_eq!(d.detail_scroll, 0);
            d.handle_key(key(KeyCode::PageDown), Some(board));
            d.handle_key(key(KeyCode::Down), Some(board));
            assert_eq!(d.detail_scroll, 0);
        });
    }

    #[test]
    fn page_down_clamps_at_max_scroll_so_page_up_responds_immediately() {
        let (old, new) = (
            numbered_lines("old line", 30),
            numbered_lines("new line", 30),
        );
        with_description_change(old, new, |board| {
            let mut d = CardHistory::new();
            // Render once so max_scroll is computed based on layout.
            render_text(&d, board);
            let max_scroll = d.detail_max_scroll.get().unwrap();
            assert!(
                max_scroll > 10,
                "expected long diff with max_scroll > 10, got {max_scroll}"
            );

            // Scroll down well past the bottom.
            for _ in 0..50 {
                d.handle_key(key(KeyCode::PageDown), Some(board));
            }
            // Detail scroll must be clamped at max_scroll, NOT overshot to 250.
            assert_eq!(d.detail_scroll, max_scroll);

            // Pressing PageUp ONCE immediately scrolls up.
            d.handle_key(key(KeyCode::PageUp), Some(board));
            assert_eq!(d.detail_scroll, max_scroll.saturating_sub(5));
        });
    }

    #[test]
    fn scrolling_to_the_bottom_reaches_the_last_word_wrapped_line() {
        // Long words wrap at word boundaries, which takes more rows than
        // cutting every `width` columns would.
        let paragraph = ["wrapping", "needs", "considerably", "more", "rows"]
            .repeat(12)
            .join(" ");
        let new = format!("{}\nTHE-LAST-LINE", vec![paragraph; 8].join("\n"));
        with_description_change(String::new(), new, |board| {
            let mut d = CardHistory::new();
            render_text(&d, board);
            for _ in 0..100 {
                d.handle_key(key(KeyCode::PageDown), Some(board));
            }
            assert!(render_text(&d, board).contains("THE-LAST-LINE"));
        });
    }

    #[test]
    fn short_history_detail_does_not_scroll() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            // Selected entry is "Added label 'foo'", which only has 5 lines and fits in the viewport.
            render_text(&d, board);
            assert_eq!(d.detail_max_scroll.get(), Some(0));

            d.handle_key(key(KeyCode::PageDown), Some(board));
            assert_eq!(d.detail_scroll, 0);

            d.handle_key(key(KeyCode::PageUp), Some(board));
            assert_eq!(d.detail_scroll, 0);
        });
    }

    #[test]
    fn page_up_clamps_overshoot_before_decrementing() {
        let (old, new) = (
            numbered_lines("old line", 20),
            numbered_lines("new line", 20),
        );
        with_description_change(old, new, |board| {
            let mut d = CardHistory::new();
            render_text(&d, board);
            let max_scroll = d.detail_max_scroll.get().unwrap();

            // Simulate an overshoot (e.g. from a window resize)
            d.detail_scroll = max_scroll + 100;
            // PageUp must immediately clamp to max_scroll and subtract 5
            d.handle_key(key(KeyCode::PageUp), Some(board));
            assert_eq!(d.detail_scroll, max_scroll.saturating_sub(5));
        });
    }

    #[test]
    fn deleting_oldest_entry_moves_selection_onto_created_row() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::Down), Some(board));
            d.handle_key(key(KeyCode::Char('d')), Some(board));
            let out = d.handle_key(key(KeyCode::Char('y')), Some(board));
            assert!(matches!(
                out.apply,
                Some(Command::DeleteHistoryEntry { index: 0, .. })
            ));
            // Row 1 stays selected: the "Created" row once the entry is gone.
            assert_eq!(d.selected, 1);
        });
    }

    #[test]
    fn any_other_key_cancels_pending_delete() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            d.handle_key(key(KeyCode::Delete), Some(board));
            d.handle_key(key(KeyCode::Char('z')), Some(board));
            let out = d.handle_key(key(KeyCode::Char('y')), Some(board));
            assert!(out.apply.is_none());
        });
    }

    #[test]
    fn close_and_help_keys() {
        with_history_board(|board| {
            let mut d = CardHistory::new();
            assert!(matches!(
                d.handle_key(key(KeyCode::Esc), Some(board)).follow,
                super::super::Follow::Close
            ));
            assert!(matches!(
                d.handle_key(key(KeyCode::Char('?')), Some(board)).follow,
                super::super::Follow::Help
            ));
            assert!(
                d.help()
                    .unwrap()
                    .rows
                    .iter()
                    .any(|(k, _)| k.contains("del"))
            );
        });
    }
}
