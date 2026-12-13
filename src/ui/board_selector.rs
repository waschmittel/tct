use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};

use crate::app::{App, AppMode};
use crate::insert::InsertSurface;

use super::widgets::text_field;

/// Width of the board-name input popup, grown for longer names.
const INPUT_POPUP_WIDTH: u16 = 40;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);

    let title = Paragraph::new(Line::from(vec![
        Span::styled(
            " TCT ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("- Terminal Card Tracker"),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(title, chunks[0]);

    if app.boards.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled(
            "  No boards yet.",
            Style::default().fg(Color::DarkGray),
        )));
        frame.render_widget(empty, chunks[1]);
    } else {
        let items: Vec<ListItem> = app
            .boards
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let selected = i == app.selected_board_idx;
                let style = Style::default().fg(b.accent_color.to_ratatui_color());
                let (style, prefix) = if selected {
                    (style.add_modifier(Modifier::BOLD), ">")
                } else {
                    (style, " ")
                };
                ListItem::new(Line::from(Span::styled(
                    format!("{prefix} {}", b.name),
                    style,
                )))
            })
            .collect();

        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(" Boards "),
        );
        let mut state = ListState::default().with_selected(Some(app.selected_board_idx));
        frame.render_stateful_widget(list, chunks[1], &mut state);
    }

    if matches!(&app.mode, AppMode::Insert)
        && let Some(handler) = app.insert.as_ref()
        && handler.surface() == InsertSurface::BoardSelector
        && let (Some(buf), Some(cursor)) = (handler.line_buffer(), handler.line_cursor())
    {
        let base_width = INPUT_POPUP_WIDTH.min(area.width.saturating_sub(4));
        text_field::render_popup(
            frame,
            area,
            base_width,
            handler.title(),
            buf,
            cursor,
            Color::Cyan,
        );
    }

    super::status_bar::render(frame, chunks[2], app);
}
