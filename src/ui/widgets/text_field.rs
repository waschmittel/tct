//! Single-line text inputs: a horizontally scrolled view of a line buffer
//! with the terminal cursor placed on its caret.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::text_units::{DisplayCol, caret_view};
use crate::ui::fit::fit_width;

/// Columns a popup needs to show all of `text`: the text, a column for the
/// caret behind it and the two borders.
fn popup_width_for(text: &str) -> u16 {
    (DisplayCol::of(text) + DisplayCol::new(3)).to_u16()
}

/// Draw `text` scrolled into the one-row `area` and, if `place_cursor`, put
/// the terminal cursor on the caret at byte `cursor`.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    text: &str,
    cursor: usize,
    style: Style,
    place_cursor: bool,
) {
    let (shown, caret) = caret_view(text, cursor, area.width.into());
    frame.render_widget(Paragraph::new(Span::styled(&text[shown], style)), area);
    let x = area.x + caret.to_u16();
    if place_cursor && x < area.x + area.width {
        frame.set_cursor_position((x, area.y));
    }
}

/// A bordered, three-row popup centered in `area`, titled `title`, holding a
/// text field with the cursor on its caret: `base_width` columns wide, grown
/// to fit `text` up to the width of `area` (the detail popup's rule for wide
/// tables, [`fit_width`]); longer text scrolls.
pub fn render_popup(
    frame: &mut Frame,
    area: Rect,
    base_width: u16,
    title: &str,
    text: &str,
    cursor: usize,
    border: Color,
) {
    const HEIGHT: u16 = 3;
    let width = fit_width(base_width, popup_width_for(text), area.width);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(HEIGHT)) / 2;
    let popup = Rect::new(x, y, width, HEIGHT);

    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    render(frame, inner, text, cursor, Style::default(), true);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text a `width`-column field shows and the caret's column.
    fn scrolled(text: &str, cursor: usize, width: usize) -> (String, usize) {
        let (shown, caret) = caret_view(text, cursor, DisplayCol::new(width));
        (text[shown].to_string(), caret.get())
    }

    #[test]
    fn scrolled_keeps_the_caret_in_view() {
        assert_eq!(scrolled("abc", 1, 10), ("abc".into(), 1));
        // Caret at the end of a too-long text: the tail shows, caret last.
        assert_eq!(scrolled("abcdef", 6, 4), ("def".into(), 3));
        // `cursor` is a byte offset: 4 is behind "äö".
        assert_eq!(scrolled("äöüß", 4, 2), ("öü".into(), 1));
    }

    #[test]
    fn scrolled_counts_display_columns() {
        // Wide chars take two columns: two of them and the caret fill five.
        assert_eq!(scrolled("日本語", 9, 5), ("本語".into(), 4));
        assert_eq!(scrolled("日本語", 3, 4), ("日本".into(), 2));
        // A combining mark takes none.
        assert_eq!(scrolled("e\u{301}x", 3, 3), ("e\u{301}x".into(), 1));
    }

    #[test]
    fn popup_width_fits_text_caret_and_borders() {
        assert_eq!(popup_width_for(""), 3);
        assert_eq!(popup_width_for("abc"), 6);
        // Display columns per cluster, not chars or bytes.
        assert_eq!(popup_width_for("日本"), 7);
        assert_eq!(popup_width_for("👨‍👩‍👧"), 5);
        assert_eq!(popup_width_for(&"x".repeat(70_000)), u16::MAX);
    }

    #[test]
    fn scrolled_in_a_zero_width_field_shows_nothing() {
        assert_eq!(scrolled("abc", 3, 0), (String::new(), 0));
        assert_eq!(scrolled("", 0, 0), (String::new(), 0));
    }
}
