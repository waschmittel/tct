use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, AppMode};
use crate::insert::InsertHandler;
use crate::insert::date_picker::DatePicker;
use crate::insert::markdown_editor::MarkdownEditor;
use crate::text_units::DisplayCol;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let mode_str = match &app.mode {
        AppMode::BoardSelector => "BOARDS",
        // Grab state lives inside Normal mode (input/normal.rs swallows
        // everything but arrows/drop keys while it's set).
        AppMode::Normal if app.grab_active => "MOVE",
        AppMode::Normal => "NORMAL",
        AppMode::CardDetail => "DETAIL",
        AppMode::Insert => "INSERT",
        AppMode::Command => "SEARCH",
        AppMode::Dialog => "DIALOG",
        AppMode::Help => "HELP",
        AppMode::Focus => "FOCUS",
    };

    let hints = match app.mode {
        AppMode::BoardSelector
        | AppMode::Normal
        | AppMode::CardDetail
        | AppMode::Dialog
        | AppMode::Focus => "?:help".to_string(),
        AppMode::Insert => app.insert.as_deref().map(insert_hint).unwrap_or_default(),
        AppMode::Command | AppMode::Help => String::new(),
    };

    // Single row: mode chip + key hints left, data dir right. Transient
    // status messages render as a toast in the top-right corner instead
    // (`super::render_status_toast`), so hints stay visible.
    let line = Line::from(vec![
        Span::styled(
            format!(" {mode_str} "),
            Style::default().fg(Color::Black).bg(app.accent_color()),
        ),
        Span::raw(" "),
        Span::styled(hints.as_str(), Style::default().fg(Color::DarkGray)),
    ]);
    frame.render_widget(Paragraph::new(line), area);

    // The chip is padded by a space on either side and followed by one.
    let used = DisplayCol::of(mode_str) + DisplayCol::new(3) + DisplayCol::of(&hints);
    render_data_dir(frame, area, app, used);
}

/// The status-bar hint while an insert handler is active. Handlers that
/// consume plain text keys show their title plus their help chord (the date
/// picker `?:help`, the description editor `F1 / Ctrl+H:help`); line
/// editors show just their title.
fn insert_hint(handler: &dyn InsertHandler) -> String {
    let title = handler.title();
    let any = handler.as_any();
    if any.is::<DatePicker>() {
        format!("{title}  ?:help")
    } else if any.is::<MarkdownEditor>() {
        format!("{title}  F1 / Ctrl+H:help")
    } else {
        title.to_string()
    }
}

/// Data dir, right-aligned on the status row. Yields to the left content:
/// shortened to fit the remaining width, dropped entirely if even
/// `…/<last component>` doesn't fit.
fn render_data_dir(frame: &mut Frame, area: Rect, app: &App, used: DisplayCol) {
    if area.height < 1 {
        return;
    }
    // 2-col gap after the left content, 1 trailing col.
    let budget = DisplayCol::from(area.width).saturating_sub(used + DisplayCol::new(3));
    let Some(dir) = shorten_path(&app.data_dir_display, budget) else {
        return;
    };
    let paragraph = Paragraph::new(Line::from(Span::styled(
        format!("{dir} "),
        Style::default().fg(Color::DarkGray),
    )))
    .right_aligned();
    frame.render_widget(paragraph, Rect::new(area.x, area.y, area.width, 1));
}

/// Fit `path` into `max` columns by dropping leading components behind `…`.
/// Returns `None` when even the last component doesn't fit.
fn shorten_path(path: &str, max: DisplayCol) -> Option<String> {
    if DisplayCol::of(path) <= max {
        return Some(path.to_string());
    }
    let parts: Vec<&str> = path.split('/').collect();
    for i in 1..parts.len() {
        let candidate = format!("…/{}", parts[i..].join("/"));
        if DisplayCol::of(&candidate) <= max {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::shorten_path;
    use crate::text_units::DisplayCol;

    #[test]
    fn fits_unchanged() {
        assert_eq!(
            shorten_path("~/.tct", DisplayCol::new(10)),
            Some("~/.tct".into())
        );
    }

    #[test]
    fn drops_leading_components() {
        assert_eq!(
            shorten_path("~/gitlab-dm/tct/.tct", DisplayCol::new(12)),
            Some("…/tct/.tct".into())
        );
    }

    #[test]
    fn wide_chars_take_two_columns() {
        // "…/プロジェクト/.tct" is 13 chars but 19 columns.
        assert_eq!(
            shorten_path("~/日本/プロジェクト/.tct", DisplayCol::new(16)),
            Some("…/.tct".into())
        );
    }

    #[test]
    fn none_when_last_component_too_long() {
        assert_eq!(
            shorten_path("~/some/very-long-component", DisplayCol::new(5)),
            None
        );
    }

    #[test]
    fn none_at_zero_budget() {
        assert_eq!(shorten_path("~/.tct", DisplayCol::new(0)), None);
    }
}
