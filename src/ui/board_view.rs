use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, AppMode};
use crate::insert::InsertSurface;
use crate::plural::count;

use super::widgets::list_widget;

/// Width of the line-input popups, grown for longer text.
const INPUT_POPUP_WIDTH: u16 = 50;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let Some(board) = app.board() else {
        return;
    };

    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);

    let accent = app.accent_color();

    // Title bar: board name, list count, active search and label filter.
    let mut title_spans = vec![
        Span::styled(
            format!(" {} ", board.meta.name),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("({})", count(board.lists.len(), "list")),
            Style::default().fg(Color::DarkGray),
        ),
    ];

    if app.search_active {
        title_spans.push(Span::raw("  "));
        title_spans.push(Span::styled(
            format!("[search: {}]", app.search_query),
            Style::default().fg(Color::Yellow),
        ));
    }
    if let Some(label) = board
        .label_filter
        .as_ref()
        .and_then(|id| board.meta.labels.iter().find(|l| l.id == *id))
    {
        title_spans.push(Span::raw("  "));
        title_spans.push(Span::styled(
            format!("[label: {}]", label.name),
            Style::default().fg(Color::Yellow),
        ));
    }

    frame.render_widget(Paragraph::new(Line::from(title_spans)), chunks[0]);

    // Lists area
    if board.lists.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled(
            "  No lists yet. Press N to create one.",
            Style::default().fg(Color::DarkGray),
        )));
        frame.render_widget(empty, chunks[1]);
    } else {
        let columns = vec![Constraint::Fill(1); board.lists.len()];
        let list_areas = Layout::horizontal(columns).split(chunks[1]);
        for (i, (list, &list_area)) in board.lists.iter().zip(list_areas.iter()).enumerate() {
            list_widget::render(frame, list_area, list, i, i == board.selected_list, app);
        }
    }

    // New card / new list / rename / due date from the board view.
    if matches!(&app.mode, AppMode::Insert)
        && let Some(handler) = app.insert.as_deref()
        && handler.surface() == InsertSurface::BoardView
    {
        let base_width = INPUT_POPUP_WIDTH.min(area.width.saturating_sub(4));
        super::render_insert_popup(frame, area, area, handler, base_width, accent);
    }

    super::status_bar::render(frame, chunks[2], app);
}
