//! Shared rendering and key helpers used by multiple dialogs.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use super::DialogHelp;
use crate::model::label::Label;

/// Prefix of the selected row in a dialog list.
const SELECTED_MARKER: &str = "» ";
/// Prefix of every other row: as wide as [`SELECTED_MARKER`], so rows align.
const UNSELECTED_MARKER: &str = "  ";

pub fn row_marker(selected: bool) -> &'static str {
    if selected {
        SELECTED_MARKER
    } else {
        UNSELECTED_MARKER
    }
}

/// Style of the selected row in lists whose rows are not otherwise colored.
pub fn selected_style(accent: Color) -> Style {
    Style::default().fg(accent).add_modifier(Modifier::BOLD)
}

/// A list row in its own `style`; when selected, behind a bold white marker
/// (it stays visible whatever color the row has) and bold itself.
pub fn marked_row(text: String, style: Style, selected: bool) -> Line<'static> {
    if selected {
        Line::from(vec![
            Span::styled(
                SELECTED_MARKER,
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(text, style.add_modifier(Modifier::BOLD)),
        ])
    } else {
        Line::from(Span::styled(format!("{UNSELECTED_MARKER}{text}"), style))
    }
}

/// A `width` × `height` rect centered in `area`.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

/// Clears `popup`, draws `block` over it and returns the area inside it.
pub fn draw_popup(frame: &mut Frame, popup: Rect, block: Block) -> Rect {
    frame.render_widget(Clear, popup);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    inner
}

/// The dimmed placeholder of a list with no rows.
pub fn render_empty(frame: &mut Frame, area: Rect, message: &str) {
    frame.render_widget(
        Paragraph::new(Span::styled(message, Style::default().fg(Color::DarkGray))),
        area,
    );
}

/// Popup listing the board's labels, each marked `●` if `is_marked`, else `○`.
pub fn render_label_marks(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    accent: Color,
    labels: &[Label],
    selected_idx: usize,
    is_marked: impl Fn(&Label) -> bool,
) {
    let height = (labels.len() as u16 + 6)
        .min(area.height.saturating_sub(4))
        .max(6);
    let width = 36u16.min(area.width.saturating_sub(4));
    let block = Block::bordered()
        .title(title)
        .border_style(Style::default().fg(accent));
    let inner = draw_popup(frame, centered(area, width, height), block);

    if labels.is_empty() {
        render_empty(frame, inner, "No labels.");
        return;
    }
    let lines: Vec<Line> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let mark = if is_marked(label) { "●" } else { "○" };
            let style = Style::default().fg(label.color.to_ratatui_color());
            marked_row(format!("{mark} {}", label.name), style, i == selected_idx)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Centered yes/no confirmation popup with a red border.
pub fn render_confirm(frame: &mut Frame, area: Rect, title: &str, message: &str) {
    let width = 50u16.min(area.width.saturating_sub(4));
    let block = Block::bordered()
        .title(format!(" {title} "))
        .border_style(Style::default().fg(Color::Red));
    let inner = draw_popup(frame, centered(area, width, 6), block);

    let lines = vec![
        Line::from(Span::styled(message, Style::default().fg(Color::White))),
        Line::raw(""),
        Line::from(vec![
            Span::styled(" y ", Style::default().fg(Color::Black).bg(Color::Red)),
            Span::raw(" Yes    "),
            Span::styled(" n ", Style::default().fg(Color::Black).bg(Color::Green)),
            Span::raw(" No"),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

/// A key pressed in a [`render_confirm`] prompt.
pub enum Answer {
    /// `y` / `Y`.
    Yes,
    /// `n` / `N` / Esc.
    No,
    /// `?`.
    Help,
    Other,
}

impl Answer {
    pub fn of(key: KeyEvent) -> Self {
        match key.code {
            KeyCode::Char('y' | 'Y') => Self::Yes,
            KeyCode::Char('n' | 'N') | KeyCode::Esc => Self::No,
            KeyCode::Char('?') => Self::Help,
            _ => Self::Other,
        }
    }
}

/// Help page of a [`render_confirm`] prompt whose `n` / Esc cancels.
pub fn confirm_help(title: &'static str, yes: &'static str) -> Option<DialogHelp> {
    Some(DialogHelp {
        title,
        rows: vec![("y", yes), ("n / esc", "cancel")],
    })
}

/// `items` without the entry at `selected`, and the selection moved onto
/// the entry that took its place (the new last one if it was the last).
pub fn without_selected<T: Clone>(items: &[T], selected: usize) -> (Vec<T>, usize) {
    let mut rest = items.to_vec();
    if selected < rest.len() {
        rest.remove(selected);
    }
    let selected = selected.min(rest.len().saturating_sub(1));
    (rest, selected)
}
