use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation};

use crate::app::{App, AppMode, LoadedBoard};
use crate::insert::InsertSurface;
use crate::insert::markdown_editor::{FindFocus, FindState, MarkdownEditor};
use crate::insert::text_area_input::CARET_COLS;
use crate::model::card::Card;
use crate::plural::count;
use crate::text_units::{Cursor, DisplayCol};

use super::fit::fit_width;
use super::markdown;
use super::widgets::{card_widget, labels, text_field};

/// Horizontal padding between the popup border and the description text.
const PAD: u16 = 2;
/// One space between the popup border and section headers / bodies.
const LEFT_PAD: u16 = 1;
/// A blank row, the divider rule, a blank row.
const DIVIDER_H: u16 = 3;
/// Width of `"» [x] "`: wrapped checklist items continue under their text.
const CHECKLIST_ITEM_INDENT: DisplayCol = DisplayCol::new(6);
/// Width of a line editor's input popup over the detail, grown for longer text.
const INPUT_POPUP_WIDTH: u16 = 50;

fn placeholder(text: &'static str) -> Vec<Line<'static>> {
    vec![Line::from(Span::styled(
        text,
        Style::default().fg(Color::DarkGray),
    ))]
}

fn header_style(accent: Color) -> Style {
    Style::default().fg(accent).add_modifier(Modifier::BOLD)
}

/// The description editor, if it is the active insert handler.
fn markdown_editor(app: &App) -> Option<&MarkdownEditor> {
    app.insert
        .as_ref()
        .and_then(|h| h.as_any().downcast_ref::<MarkdownEditor>())
}

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let Some(board) = app.board() else {
        return;
    };
    let Some(card) = board.current_card() else {
        return;
    };
    let accent = app.accent_color();

    // Sized for the text on screen: while editing, the editor's buffer.
    let editor = markdown_editor(app);
    let editor_text = editor.map(|e| e.input.textarea.lines().join("\n"));
    let popup = popup_rect(area, editor_text.as_deref().unwrap_or(&card.description));
    frame.render_widget(Clear, popup);

    // The editor stays on screen under a dialog (discard prompt) or its help.
    let editing =
        editor.filter(|_| matches!(app.mode, AppMode::Insert | AppMode::Dialog | AppMode::Help));
    let block = popup_block(app, board, card, popup, editing);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    if inner.height < 3 {
        return;
    }

    if let Some(editor) = editing {
        render_description_editor(
            frame,
            popup,
            inner,
            editor,
            matches!(app.mode, AppMode::Insert),
            accent,
            &app.caps,
        );
        return;
    }

    render_sections(frame, popup, inner, app, board, card);

    // The date picker or a line editor (e.g. a checklist item) on top.
    if matches!(&app.mode, AppMode::Insert)
        && let Some(handler) = app.insert.as_deref()
        && handler.surface() == InsertSurface::CardDetail
    {
        // Short text fits the detail popup; longer text may outgrow it up
        // to the screen, as a wide table does.
        let base_width = INPUT_POPUP_WIDTH.min(popup.width.saturating_sub(2));
        super::render_insert_popup(frame, area, popup, handler, base_width, accent);
    }
}

/// The popup, centered: 80% of the screen, but no wider than the wrapped
/// description needs — unless a table in `description` needs more (tables
/// never wrap), up to the terminal width.
pub(super) fn popup_rect(area: Rect, description: &str) -> Rect {
    let frame_w = 2 * PAD + 2;
    let max_width = markdown::WRAP_WIDTH.to_u16() + frame_w;
    let table_width = markdown::widest_table_line(description)
        .to_u16()
        .saturating_add(frame_w);
    let base = four_fifths(area.width).max(40).min(max_width);
    let width = fit_width(base, table_width, area.width);
    let height = four_fifths(area.height)
        .max(20)
        .min(area.height.saturating_sub(2));
    let x = (area.width.saturating_sub(width)) / 2;
    let y = (area.height.saturating_sub(height)) / 2;
    Rect::new(x, y, width, height)
}

/// 80 % of `n`, computed wide so huge terminals cannot overflow `u16`.
fn four_fifths(n: u16) -> u16 {
    (u32::from(n) * 4 / 5) as u16
}

/// The popup frame: the card title, the date stamps the board shows and,
/// while editing, the help hint and the paste-mode badge.
fn popup_block(
    app: &App,
    board: &LoadedBoard,
    card: &Card,
    popup: Rect,
    editing: Option<&MarkdownEditor>,
) -> Block<'static> {
    let accent = app.accent_color();
    let title = if editing.is_some() {
        format!(" {} (editing description) ", card.title)
    } else {
        format!(" {} ", card.title)
    };
    let mut block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent));
    let stamp_style = Style::default().fg(accent);
    if board.meta.show_updated_date
        && let Some(line) =
            card_widget::date_stamp(card.last_changed_at(), stamp_style, popup.width)
    {
        block = block.title_top(line);
    }
    if let Some(editor) = editing
        && matches!(app.mode, AppMode::Insert | AppMode::Help)
    {
        if editor.paste_mode() {
            let badge = Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD);
            block =
                block.title_bottom(Line::from(Span::styled(" PASTE MODE ", badge)).right_aligned());
        }
        let hint = match popup.width {
            24.. => Some(" F1 / Ctrl+H:help "),
            12.. => Some(" F1:help "),
            _ => None,
        };
        if let Some(text) = hint {
            block = block.title_bottom(Line::from(Span::styled(
                text,
                Style::default().fg(Color::DarkGray),
            )));
        }
    }
    if board.meta.show_created_date
        && let Some(line) = card_widget::date_stamp(card.created_at, stamp_style, popup.width)
    {
        block = block.title_bottom(line);
    }
    block
}

/// The read view: description, checklist, labels and due date, each below
/// the last, separated by dividers.
fn render_sections(
    frame: &mut Frame,
    popup: Rect,
    inner: Rect,
    app: &App,
    board: &LoadedBoard,
    card: &Card,
) {
    let accent = app.accent_color();
    // The popup is capped at WRAP_WIDTH + padding, so the inner width
    // already bounds the wrap width.
    let desc_w = inner.width.saturating_sub(PAD * 2);
    // Sections (headers, checklist, labels, due) sit one space off the
    // left and right borders so text doesn't touch the frame.
    let body_w = inner.width.saturating_sub(LEFT_PAD * 2);

    // Empty sections are hidden to avoid wasted space. Exception for
    // discoverability: when every section is empty, all of them show
    // (with their placeholders).
    let resolved = card.resolved_labels(&board.meta.labels);
    let show_all = card.description.is_empty()
        && card.checklist.is_empty()
        && resolved.is_empty()
        && card.due_date.is_none();
    let show_desc = show_all || !card.description.is_empty();
    let show_checklist = show_all || !card.checklist.is_empty();
    let show_labels = show_all || !resolved.is_empty();
    let show_due = show_all || card.due_date.is_some();

    let desc_lines = if show_desc {
        description_lines(card, desc_w.into(), accent)
    } else {
        Vec::new()
    };
    let (checklist_lines, checklist_items) = if show_checklist {
        checklist_lines(app, board.detail_item_idx, card, body_w.into())
    } else {
        (Vec::new(), Vec::new())
    };
    let labels_lines = match (show_labels, resolved.is_empty()) {
        (false, _) => Vec::new(),
        (true, true) => placeholder("  (no labels)"),
        // Same look as on the card in the list view: [name] chips on the
        // label's color, side by side, wrapped at chip boundaries.
        (true, false) => labels::label_lines(&resolved, body_w.into(), false),
    };
    let due_lines = if show_due {
        due_lines(card)
    } else {
        Vec::new()
    };

    // Labels and due date are small: they get their full height. The
    // description and the checklist share the rest and scroll.
    let labels_full = labels_lines.len() as u16;
    let due_full = due_lines.len() as u16;
    let visible_sections = [show_desc, show_checklist, show_labels, show_due]
        .iter()
        .filter(|s| **s)
        .count() as u16;
    let dividers_h = visible_sections.saturating_sub(1) * DIVIDER_H;
    // One header row per shown section; the description has none.
    let header_h = |shown: bool| u16::from(shown);
    let bottom_h = header_h(show_labels) + labels_full + header_h(show_due) + due_full;
    // The top blank row and the checklist header.
    let fixed_top = 1 + header_h(show_checklist);
    let available = inner
        .height
        .saturating_sub(fixed_top + dividers_h + bottom_h);

    let desc_full = desc_lines.len() as u16;
    let ck_full = checklist_lines.len() as u16;
    let (desc_h, ck_h) = split_available(desc_full, ck_full, available);

    let desc_max_scroll = desc_full.saturating_sub(desc_h);
    let desc_scroll = (board.detail_scroll as u16).min(desc_max_scroll);
    // Report the effective max back to the input layer so scroll keys clamp
    // against what is actually rendered.
    board.detail_max_scroll.set(desc_max_scroll as usize);

    // Scroll the checklist so the selected item's last line is visible.
    let ck_scroll = if ck_h == 0 {
        0
    } else {
        let (start, h) = checklist_items
            .get(board.detail_item_idx)
            .copied()
            .unwrap_or((0, 1));
        ((start + h) as u16)
            .saturating_sub(ck_h)
            .min(ck_full.saturating_sub(ck_h))
    };

    let mut out = SectionWriter {
        frame,
        inner,
        accent,
        y: inner.y + 1,
        divider: None,
    };

    if show_desc {
        if desc_h > 0 && out.has_room() {
            let y = out.y;
            let paragraph = Paragraph::new(desc_lines).scroll((desc_scroll, 0));
            out.frame
                .render_widget(paragraph, Rect::new(inner.x + PAD, y, desc_w, desc_h));
            if desc_full > desc_h {
                // positions = max_scroll + 1 so the thumb reaches the track
                // bottom at max scroll (ratatui puts it there only when
                // position == content_length - 1).
                render_scrollbar(
                    out.frame,
                    Rect::new(popup.x, y, popup.width, desc_h),
                    (desc_max_scroll + 1) as usize,
                    desc_scroll as usize,
                    accent,
                    app.caps.scrollbar_thumb(),
                );
            }
            out.y += desc_h;
        }
        // The divider below the description is heavier.
        out.divider = Some("═");
    }

    if show_checklist {
        out.pending_divider();
        let header = match card.checklist_progress() {
            Some((done, total)) if ck_full > ck_h => {
                format!("Checklist [{done}/{total}]  ({} hidden)", ck_full - ck_h)
            }
            Some((done, total)) => format!("Checklist [{done}/{total}]"),
            None => "Checklist".to_string(),
        };
        out.header(header);
        if ck_h > 0 && out.has_room() {
            let start = ck_scroll as usize;
            let end = (start + ck_h as usize).min(checklist_lines.len());
            out.body(checklist_lines[start..end].to_vec(), ck_h);
        }
        out.divider = Some("─");
    }

    if show_labels {
        out.pending_divider();
        out.header("Labels".to_string());
        if labels_full > 0 && out.has_room() {
            out.body(labels_lines, labels_full.min(out.remaining()));
        }
        out.divider = Some("─");
    }

    if show_due {
        out.pending_divider();
        out.header("Due Date".to_string());
        if due_full > 0 && out.has_room() {
            out.body(due_lines, due_full.min(out.remaining()));
        }
    }
}

/// Draws the detail's sections top to bottom from row `y` on.
struct SectionWriter<'a, 'f> {
    frame: &'a mut Frame<'f>,
    inner: Rect,
    accent: Color,
    y: u16,
    /// The divider glyph due before the next section, if one precedes it.
    divider: Option<&'static str>,
}

impl SectionWriter<'_, '_> {
    fn bottom(&self) -> u16 {
        self.inner.y + self.inner.height
    }

    fn has_room(&self) -> bool {
        self.y < self.bottom()
    }

    fn remaining(&self) -> u16 {
        self.bottom().saturating_sub(self.y)
    }

    fn pending_divider(&mut self) {
        if let Some(glyph) = self.divider.take()
            && self.y + DIVIDER_H <= self.bottom()
        {
            render_divider(self.frame, self.inner, self.y, glyph);
            self.y += DIVIDER_H;
        }
    }

    fn header(&mut self, text: String) {
        if self.has_room() {
            let line = Line::from(Span::styled(text, header_style(self.accent)));
            self.frame
                .render_widget(Paragraph::new(line), self.body_area(1));
            self.y += 1;
        }
    }

    fn body(&mut self, lines: Vec<Line<'static>>, height: u16) {
        self.frame
            .render_widget(Paragraph::new(lines), self.body_area(height));
        self.y += height;
    }

    fn body_area(&self, height: u16) -> Rect {
        let width = self.inner.width.saturating_sub(LEFT_PAD * 2);
        Rect::new(self.inner.x + LEFT_PAD, self.y, width, height)
    }
}

fn description_lines(card: &Card, width: DisplayCol, accent: Color) -> Vec<Line<'static>> {
    if card.description.is_empty() {
        placeholder("(no description)")
    } else if width == DisplayCol::ZERO {
        Vec::new()
    } else {
        markdown::MarkdownRenderer::new(&card.description, width, accent)
            .render()
            .lines()
            .to_vec()
    }
}

/// The checklist's lines, plus each item's (first line, line count): long
/// items wrap, so the selection-driven scroll needs to know where they are.
fn checklist_lines(
    app: &App,
    selected: usize,
    card: &Card,
    width: DisplayCol,
) -> (Vec<Line<'static>>, Vec<(usize, usize)>) {
    if card.checklist.is_empty() {
        return (placeholder("  (no items)"), Vec::new());
    }
    let accent = app.accent_color();
    let mut lines = Vec::new();
    let mut items = Vec::new();
    for (i, item) in card.checklist.iter().enumerate() {
        let active = i == selected;
        let check = if item.completed {
            app.caps.check_mark()
        } else {
            " "
        };
        let style = if active {
            header_style(accent)
        } else if item.completed {
            Style::default().fg(Color::Green)
        } else {
            Style::default()
        };
        let prefix = if active { "» " } else { "  " };
        let wrapped = markdown::wrap_spans_with_indent(
            vec![Span::styled(
                format!("{prefix}[{check}] {}", item.text),
                style,
            )],
            width,
            CHECKLIST_ITEM_INDENT,
        );
        items.push((lines.len(), wrapped.len()));
        lines.extend(wrapped);
    }
    (lines, items)
}

/// The due date and how far away it is.
fn due_lines(card: &Card) -> Vec<Line<'static>> {
    let Some(due) = card.due_date else {
        return placeholder("  (no due date)");
    };
    let today = chrono::Local::now().date_naive();
    let (status, color) = due_status((due - today).num_days());
    vec![
        Line::from(Span::styled(
            format!("  {}", due.format("%Y-%m-%d")),
            Style::default().fg(Color::White),
        )),
        Line::from(Span::styled(
            format!("  {status}"),
            Style::default().fg(color),
        )),
    ]
}

/// How far away a due date `days` from today is, colored by urgency.
fn due_status(days: i64) -> (String, Color) {
    let n = count(days.unsigned_abs() as usize, "day");
    match days {
        ..0 => (format!("{n} overdue"), Color::Red),
        0 => ("Due today!".to_string(), Color::Yellow),
        1..=3 => (format!("Due in {n}"), Color::Yellow),
        _ => (format!("Due in {n}"), Color::Green),
    }
}

fn render_divider(frame: &mut Frame, inner: Rect, y: u16, glyph: &str) {
    let divider_area = Rect::new(inner.x, y, inner.width, DIVIDER_H);
    let lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            glyph.repeat(inner.width as usize),
            Style::default().fg(Color::DarkGray),
        )),
        Line::raw(""),
    ];
    frame.render_widget(Paragraph::new(lines), divider_area);
}

/// Split `available` rows between the description and the checklist: both
/// whole if they fit; else a section that fits into half keeps its height
/// and the other gets the rest; else each gets half, the longer one the odd
/// row.
fn split_available(desc_full: u16, ck_full: u16, available: u16) -> (u16, u16) {
    if available == 0 {
        return (0, 0);
    }
    if desc_full + ck_full <= available {
        return (desc_full, ck_full);
    }
    let half = available / 2;
    let other_half = available - half;
    if desc_full <= half {
        return (desc_full, available - desc_full);
    }
    if ck_full <= half {
        return (available - ck_full, ck_full);
    }
    if desc_full >= ck_full {
        (other_half, half)
    } else {
        (half, other_half)
    }
}

fn render_description_editor(
    frame: &mut Frame,
    popup: Rect,
    inner: Rect,
    editor: &MarkdownEditor,
    show_find_cursor: bool,
    accent: Color,
    caps: &crate::term_caps::TermCaps,
) {
    let thumb_symbol = caps.scrollbar_thumb();
    // Highlights are rebuilt after every key/paste; a missed path shows stale colors.
    debug_assert!(
        editor.highlights_are_current(),
        "syntax highlights are stale"
    );
    let textarea = &editor.input.textarea;
    let find = editor.find_state();
    // The find bar (a separator plus one or two input rows) only shows when
    // two editor rows remain beside it.
    let bar_h = find.map_or(0, |f| {
        let needed = if f.replace_mode { 3 } else { 2 };
        if inner.height >= needed + 2 {
            needed
        } else {
            0
        }
    });
    let editor_h = inner.height.saturating_sub(bar_h);

    // The read view's wrap width (inner width minus padding) plus the
    // column the textarea keeps for the caret, so both wrap alike. The text
    // sits one space off the left border.
    let width = inner.width.saturating_sub(PAD * 2) + CARET_COLS;
    let editor_area = Rect::new(inner.x + LEFT_PAD, inner.y, width, editor_h);
    // A heading jumped to goes to the top (ADR-0039).
    if editor.take_scroll_to_cursor() {
        let text_w = DisplayCol::from(width - CARET_COLS);
        let rows = markdown::EditorRows::new(textarea.lines(), text_w, accent);
        let pos = crate::text_units::Cursor::pos(textarea);
        let row = rows.screen_row(pos.row, pos.col.byte_in(&textarea.lines()[pos.row]));
        textarea.set_viewport_top_row(u16::try_from(row).unwrap_or(u16::MAX));
    }
    frame.render_widget(textarea, editor_area);

    // Scrollbar tracks the cursor's data line — the textarea keeps the
    // cursor in view, so this follows the viewport closely enough.
    // Thumb is drawn over the right border between the corners.
    let total = textarea.lines().len();
    if total > editor_h as usize {
        let cursor_row = textarea.pos().row;
        let track = Rect::new(popup.x, popup.y + 1, popup.width, editor_h);
        render_scrollbar(frame, track, total, cursor_row, accent, thumb_symbol);
    }

    if let Some(find) = find
        && bar_h > 0
    {
        let bar_area = Rect::new(inner.x, inner.y + editor_h, inner.width, bar_h);
        render_find_bar(frame, bar_area, find, show_find_cursor, accent);
    }
}

/// A `[chip]` of the find bar: inverted when focused, accented when its
/// option is on.
fn chip(
    text: &'static str,
    focused: bool,
    active: bool,
    accent: Color,
    inactive: Color,
) -> Span<'static> {
    let style = if focused {
        Style::default()
            .fg(Color::Black)
            .bg(accent)
            .add_modifier(Modifier::BOLD)
    } else if active {
        header_style(accent)
    } else {
        Style::default().fg(inactive)
    };
    Span::styled(text, style)
}

pub(super) fn render_find_bar(
    frame: &mut Frame,
    area: Rect,
    find: &FindState,
    show_cursor: bool,
    accent: Color,
) {
    const MIN_ROW_WIDTH: u16 = 10;
    let separator = Line::from(Span::styled(
        "─".repeat(area.width as usize),
        Style::default().fg(Color::DarkGray),
    ));
    frame.render_widget(
        Paragraph::new(separator),
        Rect::new(area.x, area.y, area.width, 1),
    );

    let row = |offset: u16| {
        Rect::new(
            area.x + LEFT_PAD,
            area.y + offset,
            area.width.saturating_sub(LEFT_PAD * 2),
            1,
        )
    };
    if row(1).width < MIN_ROW_WIDTH {
        return;
    }
    let label_style = |focus: FindFocus| {
        if find.focus == focus {
            header_style(accent)
        } else {
            Style::default().fg(Color::DarkGray)
        }
    };

    let mut find_chips = Vec::new();
    if let Some(status) = find.status_label() {
        let status_style = if find.regex_error || find.matches.is_empty() {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        find_chips.push(Span::styled(status, status_style));
        find_chips.push(Span::raw("  "));
    }
    find_chips.extend([
        chip(
            "[Aa]",
            find.focus == FindFocus::CaseSensitive,
            find.case_sensitive,
            accent,
            Color::DarkGray,
        ),
        Span::raw(" "),
        chip(
            "[.*]",
            find.focus == FindFocus::Regex,
            find.use_regex,
            accent,
            Color::DarkGray,
        ),
    ]);
    // Labels padded to one width, so both inputs start in the same column.
    let find_label = if find.replace_mode {
        "Find:    "
    } else {
        "Find: "
    };
    render_bar_row(
        frame,
        row(1),
        Span::styled(find_label, label_style(FindFocus::Query)),
        &find.query.buffer,
        find.query.cursor,
        show_cursor && find.focus == FindFocus::Query,
        Line::from(find_chips),
    );

    if find.replace_mode && area.height >= 3 {
        let replace_chips = Line::from(vec![
            chip(
                "[Replace]",
                find.focus == FindFocus::ReplaceOne,
                false,
                accent,
                Color::Gray,
            ),
            Span::raw(" "),
            chip(
                "[All]",
                find.focus == FindFocus::ReplaceAll,
                false,
                accent,
                Color::Gray,
            ),
        ]);
        render_bar_row(
            frame,
            row(2),
            Span::styled("Replace: ", label_style(FindFocus::Replace)),
            &find.replace.buffer,
            find.replace.cursor,
            show_cursor && find.focus == FindFocus::Replace,
            replace_chips,
        );
    }
}

/// One find-bar row: label, scrolled input, and `chips` right-aligned —
/// dropped when the row is too narrow for them.
fn render_bar_row(
    frame: &mut Frame,
    area: Rect,
    label: Span<'static>,
    text: &str,
    cursor: usize,
    place_cursor: bool,
    chips: Line<'static>,
) {
    let label_w = DisplayCol::of(&label.content).to_u16();
    let chips_w: DisplayCol = chips.spans.iter().map(|s| DisplayCol::of(&s.content)).sum();
    let chips_w = chips_w.to_u16();
    let show_chips = area.width > label_w + chips_w + 2;
    let input_w = if show_chips {
        area.width.saturating_sub(label_w + chips_w + 1)
    } else {
        area.width.saturating_sub(label_w)
    };

    frame.render_widget(
        Paragraph::new(Line::from(label)),
        Rect::new(area.x, area.y, label_w.min(area.width), 1),
    );
    if input_w > 0 {
        let input_area = Rect::new(area.x + label_w, area.y, input_w, 1);
        let style = Style::default().fg(Color::White);
        text_field::render(frame, input_area, text, cursor, style, place_cursor);
    }
    if show_chips {
        let x = area.x + area.width.saturating_sub(chips_w);
        frame.render_widget(Paragraph::new(chips), Rect::new(x, area.y, chips_w, 1));
    }
}

/// `positions` is the number of thumb positions: the thumb sits at the track
/// bottom when `position == positions - 1`.
pub(super) fn render_scrollbar(
    frame: &mut Frame,
    area: Rect,
    positions: usize,
    position: usize,
    accent: Color,
    thumb_symbol: &str,
) {
    let mut state = ratatui::widgets::ScrollbarState::new(positions)
        .position(position)
        .viewport_content_length(area.height as usize);
    frame.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(None)
            .thumb_symbol(thumb_symbol)
            .style(Style::default().fg(accent)),
        area,
        &mut state,
    );
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use super::{due_status, popup_rect};

    #[test]
    fn popup_fits_huge_and_tiny_terminals() {
        let huge = Rect::new(0, 0, u16::MAX, u16::MAX);
        let popup = popup_rect(huge, "| wide | table |");
        assert!(popup.right() <= huge.right() && popup.bottom() <= huge.bottom());

        let tiny = Rect::new(0, 0, 3, 2);
        let popup = popup_rect(tiny, "");
        assert!(popup.width <= 1 && popup.height == 0);
    }

    #[test]
    fn due_status_counts_days_in_singular_and_plural() {
        let text = |days| due_status(days).0;
        assert_eq!(text(-2), "2 days overdue");
        assert_eq!(text(-1), "1 day overdue");
        assert_eq!(text(0), "Due today!");
        assert_eq!(text(1), "Due in 1 day");
        assert_eq!(text(4), "Due in 4 days");
    }
}
