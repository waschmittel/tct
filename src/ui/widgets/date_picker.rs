use chrono::{Datelike, Month, NaiveDate, Weekday};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

const POPUP_WIDTH: u16 = 25;
const POPUP_HEIGHT: u16 = 12;
/// Seven days of " dd".
const CALENDAR_WIDTH: u16 = 21;
const WEEKDAYS: &str = " Mo Tu We Th Fr Sa Su";

pub fn render(
    frame: &mut Frame,
    area: Rect,
    buffer: &str,
    cursor: usize,
    picker_date: Option<NaiveDate>,
    accent: Color,
) {
    let width = POPUP_WIDTH.min(area.width.saturating_sub(2));
    let height = POPUP_HEIGHT.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let dialog = Rect::new(x, y, width, height);

    frame.render_widget(Clear, dialog);

    let title_style = Style::default().fg(accent).add_modifier(Modifier::BOLD);
    let block = Block::default()
        .title(Line::from(Span::styled(
            " Due Date (YYYY-MM-DD) ",
            title_style,
        )))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent));
    let inner = block.inner(dialog);
    frame.render_widget(block, dialog);

    if inner.width == 0 || inner.height < 4 {
        return;
    }

    // Center the calendar block inside the popup.
    let content_w = CALENDAR_WIDTH.min(inner.width);
    let content = Rect::new(
        inner.x + (inner.width - content_w) / 2,
        inner.y,
        content_w,
        inner.height,
    );

    let chunks = Layout::vertical([
        Constraint::Length(1), // text input
        Constraint::Length(1), // blank
        Constraint::Length(1), // month header
        Constraint::Length(1), // day-of-week header
        Constraint::Min(6),    // calendar grid
    ])
    .split(content);

    // Text input line, indented one column to line up with the grid cells.
    let input_area = Rect::new(
        chunks[0].x + 1,
        chunks[0].y,
        chunks[0].width.saturating_sub(1),
        1,
    );
    let visible_w = input_area.width as usize;
    let cursor_char_idx = buffer[..cursor.min(buffer.len())].chars().count();
    let scroll = cursor_char_idx.saturating_sub(visible_w.saturating_sub(1));
    let visible: String = buffer.chars().skip(scroll).take(visible_w).collect();
    frame.render_widget(Paragraph::new(visible), input_area);
    let cx = input_area.x + (cursor_char_idx - scroll) as u16;
    if cx < input_area.x + input_area.width {
        frame.set_cursor_position((cx, input_area.y));
    }

    // The calendar shows the typed date's month, today's while the input
    // does not parse.
    let date = picker_date.unwrap_or_else(|| chrono::Local::now().date_naive());
    let month = Month::try_from(date.month() as u8).map_or("", |m| m.name());
    let month_title = format!("{month} {}", date.year());
    let title_pad = (chunks[2].width as usize).saturating_sub(month_title.chars().count()) / 2;
    let month_line = format!("{:pad$}{}", "", month_title, pad = title_pad);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(month_line, title_style))),
        chunks[2],
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            WEEKDAYS,
            Style::default().fg(Color::DarkGray),
        ))),
        chunks[3],
    );
    frame.render_widget(Paragraph::new(build_grid(date, accent)), chunks[4]);
}

/// Days of the month, Monday-first weeks: each day is " dd", leading blanks
/// pad the first week to the weekday of the 1st.
fn build_grid(selected: NaiveDate, accent: Color) -> Vec<Line<'static>> {
    let first = selected.with_day(1).expect("every month has a 1st");
    let leading = first.weekday().num_days_from_monday() as usize;
    let today = chrono::Local::now().date_naive();

    let mut weeks = Vec::new();
    let mut week: Vec<Span<'static>> = vec![Span::raw("   "); leading];
    for date in first.iter_days().take(selected.num_days_in_month().into()) {
        let style = if date == selected {
            Style::default()
                .fg(Color::Black)
                .bg(accent)
                .add_modifier(Modifier::BOLD)
        } else if date == today {
            Style::default().fg(accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        week.push(Span::raw(" "));
        week.push(Span::styled(format!("{:>2}", date.day()), style));
        if date.weekday() == Weekday::Sun {
            weeks.push(Line::from(std::mem::take(&mut week)));
        }
    }
    if !week.is_empty() {
        weeks.push(Line::from(week));
    }
    weeks
}
