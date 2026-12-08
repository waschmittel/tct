//! Single-line text inputs: a horizontally scrolled view of a line buffer
//! with the terminal cursor placed on its caret.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

/// The part of `text` a `width`-column field shows, scrolled so the caret at
/// byte offset `cursor` stays in view: the visible text and the caret's
/// column within it.
fn scrolled(text: &str, cursor: usize, width: usize) -> (String, usize) {
    // A field squeezed to nothing by a tiny terminal shows nothing.
    if width == 0 {
        return (String::new(), 0);
    }
    let caret = text[..cursor].chars().count();
    let scroll = if caret >= width { caret - width + 1 } else { 0 };
    let visible = text.chars().skip(scroll).take(width).collect();
    (visible, caret - scroll)
}

/// Draw `text` scrolled into the one-row `area` and, if `place_cursor`, put
/// the terminal cursor on the caret.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    text: &str,
    cursor: usize,
    style: Style,
    place_cursor: bool,
) {
    let (visible, caret) = scrolled(text, cursor, area.width as usize);
    frame.render_widget(Paragraph::new(Span::styled(visible, style)), area);
    let x = area.x + caret as u16;
    if place_cursor && x < area.x + area.width {
        frame.set_cursor_position((x, area.y));
    }
}

/// A bordered, three-row popup of `width` columns centered in `area`, titled
/// `title`, holding a text field with the cursor on its caret.
pub fn render_popup(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    title: &str,
    text: &str,
    cursor: usize,
    border: Color,
) {
    const HEIGHT: u16 = 3;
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
    use super::scrolled;

    #[test]
    fn scrolled_keeps_the_caret_in_view() {
        assert_eq!(scrolled("abc", 1, 10), ("abc".into(), 1));
        // Caret at the end of a too-long text: the tail shows, caret last.
        assert_eq!(scrolled("abcdef", 6, 4), ("def".into(), 3));
        // `cursor` is a byte offset: 4 is behind "äö".
        assert_eq!(scrolled("äöüß", 4, 2), ("öü".into(), 1));
    }

    #[test]
    fn scrolled_in_a_zero_width_field_shows_nothing() {
        assert_eq!(scrolled("abc", 3, 0), (String::new(), 0));
        assert_eq!(scrolled("", 0, 0), (String::new(), 0));
    }
}
