use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::App;
use crate::model::card::Card;
use crate::model::label::Label;
use crate::model::list::CardList;

use super::card_widget;

/// A card frame's top and bottom (or left and right) border.
const CARD_BORDERS: u16 = 2;
/// Height reserved for a card id whose card is not loaded.
const MISSING_CARD_HEIGHT: u16 = 3;

/// Returns the rendered height (including borders) for a card in a list
/// column. Counts the exact lines the card widget renders (styles don't
/// affect the count), so height and content can't drift apart.
pub fn card_height(card: &Card, board_labels: &[Label], card_inner_width: u16) -> u16 {
    let inner_lines = card_widget::card_lines(
        card,
        board_labels,
        card_inner_width,
        Style::default(),
        false,
    )
    .len() as u16;
    CARD_BORDERS + inner_lines
}

pub fn render(
    frame: &mut Frame,
    area: Rect,
    list: &CardList,
    list_index: usize,
    is_selected: bool,
    app: &App,
) {
    let Some(board) = app.board() else {
        return;
    };
    let accent = app.accent_color();

    let (border_style, title_style) = if is_selected {
        (
            Style::default().fg(accent),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        )
    } else {
        (
            Style::default().fg(Color::DarkGray),
            Style::default().fg(Color::White),
        )
    };
    let active_count = board.visible_cards(list_index, None).len();
    let count_label = if app.search().is_some() {
        let filtered_count = board.visible_cards(list_index, app.search()).len();
        format!("{filtered_count}/{active_count}")
    } else {
        format!("{active_count}")
    };
    let block = Block::default()
        .title_top(Line::styled(
            format!(" {} ({}) ", list.name, count_label),
            title_style,
        ))
        .borders(Borders::ALL)
        .border_style(border_style);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    // The selection indexes the list's cards without the search filter.
    let selected_card_idx = board.selected_card.get(list_index).copied().unwrap_or(0);
    let selected_card_id = board
        .visible_cards(list_index, None)
        .get(selected_card_idx)
        .map(|&i| list.card_ids[i].as_str());

    let visible_cards: Vec<&str> = board
        .visible_cards(list_index, app.search())
        .into_iter()
        .map(|i| list.card_ids[i].as_str())
        .collect();

    let stored_scroll = board.scroll_offset.get(list_index);
    if visible_cards.is_empty() {
        if let Some(cell) = stored_scroll {
            cell.set(0);
        }
        let empty = Paragraph::new(Span::styled(
            " (empty)",
            Style::default().fg(Color::DarkGray),
        ));
        frame.render_widget(empty, inner);
        return;
    }

    let card_inner_width = inner.width.saturating_sub(CARD_BORDERS);
    let heights: Vec<u16> = visible_cards
        .iter()
        .map(|&id| {
            board.cards.get(id).map_or(MISSING_CARD_HEIGHT, |c| {
                card_height(c, &board.meta.labels, card_inner_width)
            })
        })
        .collect();
    let selected_pos = selected_card_id
        .and_then(|sid| visible_cards.iter().position(|&id| id == sid))
        .unwrap_or(0);
    let scroll = reconcile_scroll(
        &heights,
        selected_pos,
        stored_scroll.map_or(0, |c| c.get()),
        inner.height,
    );
    if let Some(cell) = stored_scroll {
        cell.set(scroll);
    }

    let mut y_offset = 0u16;
    let mut rendered_count = 0usize;
    for (&card_id, &height) in visible_cards.iter().zip(&heights).skip(scroll) {
        let Some(card) = board.cards.get(card_id) else {
            continue;
        };
        if y_offset + height > inner.height {
            break;
        }
        let card_area = Rect::new(inner.x, inner.y + y_offset, inner.width, height);
        card_widget::render(
            frame,
            card_area,
            card,
            card_widget::Look {
                selected: is_selected && Some(card_id) == selected_card_id,
                dimmed: false,
                accent,
                caps: app.caps,
            },
            &board.meta.labels,
            card_widget::DateStamps {
                created: board.meta.show_created_date,
                updated: board.meta.show_updated_date,
            },
        );
        y_offset += height;
        rendered_count += 1;
    }

    // Scroll indicators, accent-colored so users notice hidden cards.
    if scroll > 0 {
        render_hidden_count(frame, inner, inner.y, format!("▲ +{scroll}"), accent);
    }
    let below = visible_cards.len().saturating_sub(scroll + rendered_count);
    if below > 0 {
        let bottom = inner.y + inner.height.saturating_sub(1);
        render_hidden_count(frame, inner, bottom, format!("▼ +{below}"), accent);
    }

    // Scroll thumb drawn over the right border, between the corners.
    if rendered_count < visible_cards.len() {
        // One position per scroll offset: the thumb reaches the bottom
        // exactly when the last card is in view.
        let positions = visible_cards.len() - rendered_count + 1;
        let mut state = ScrollbarState::new(positions)
            .position(scroll)
            .viewport_content_length(rendered_count);
        let thumb_style = if is_selected {
            Style::default().fg(accent)
        } else {
            Style::default().fg(Color::Gray)
        };
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_symbol(None)
                .thumb_symbol(app.caps.scrollbar_thumb())
                .style(thumb_style),
            area.inner(Margin::new(0, 1)),
            &mut state,
        );
    }
}

/// How many cards from `start` on fit into `viewport` rows.
fn fitting_from(heights: &[u16], start: usize, viewport: u16) -> usize {
    fitting(heights[start..].iter(), viewport)
}

/// How many of `heights`, taken in order, fit into `viewport` rows together.
fn fitting<'a>(heights: impl Iterator<Item = &'a u16>, viewport: u16) -> usize {
    let mut used = 0u16;
    heights
        .take_while(|&&h| {
            used += h;
            used <= viewport
        })
        .count()
}

/// The first visible card for the stored scroll offset `stored` (ADR-0010):
/// unchanged while the card at `selected` is in view, else the
/// least scroll that shows it — at the top when it is above the viewport, at
/// the bottom when below. Scrolled to the end, the list then pulls cards in
/// from above while they fit, so no rows stay empty.
fn reconcile_scroll(heights: &[u16], selected: usize, stored: usize, viewport: u16) -> usize {
    let mut scroll = stored.min(heights.len().saturating_sub(1));
    let mut shown = fitting_from(heights, scroll, viewport);
    if selected < scroll {
        scroll = selected;
        shown = fitting_from(heights, scroll, viewport);
    } else if shown == 0 || selected >= scroll + shown {
        let fit_above = fitting(heights[..=selected].iter().rev(), viewport);
        scroll = selected.saturating_sub(fit_above.saturating_sub(1));
        shown = fitting_from(heights, scroll, viewport);
    }

    if scroll > 0 && scroll + shown == heights.len() {
        let mut used: u16 = heights[scroll..].iter().sum();
        while scroll > 0 && used + heights[scroll - 1] <= viewport {
            used += heights[scroll - 1];
            scroll -= 1;
        }
    }
    scroll
}

/// `▲ +n` / `▼ +n` at the right end of row `y`.
fn render_hidden_count(frame: &mut Frame, inner: Rect, y: u16, label: String, accent: Color) {
    let w = label.chars().count() as u16 + 1;
    let indicator = Paragraph::new(Span::styled(
        label,
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    ));
    let x = inner.x + inner.width.saturating_sub(w);
    frame.render_widget(indicator, Rect::new(x, y, w, 1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_height_with_info_no_labels() {
        let mut card = Card::new("Title".into());
        card.description = "desc".into();
        // title(1) + info(1) + borders(2) = 4
        assert_eq!(card_height(&card, &[], 20), 4);
    }

    #[test]
    fn card_height_title_only() {
        let card = Card::new("Title".into());
        // title(1) + borders(2) = 3
        assert_eq!(card_height(&card, &[], 20), 3);
    }

    #[test]
    fn card_height_counts_wrapped_title_and_labels() {
        let label = Label::new(
            "a rather long label".into(),
            crate::model::label::LabelColor::Red,
        );
        let mut card = Card::new("one two three four".into());
        card.label_ids = vec![label.id.clone()];
        card.description = "desc".into();
        // width 9: title wraps to 3 ("one two"/"three"/"four"),
        // "[a rather long label]" (21) cut to one line, info(1), borders(2)
        assert_eq!(card_height(&card, &[label], 9), 7);
    }

    #[test]
    fn scroll_stays_while_the_selection_is_in_view() {
        let heights = [3; 10];
        // Rows 9: three cards fit.
        assert_eq!(reconcile_scroll(&heights, 4, 3, 9), 3);
        assert_eq!(reconcile_scroll(&heights, 5, 3, 9), 3);
    }

    #[test]
    fn scroll_follows_a_selection_out_of_view() {
        let heights = [3; 10];
        // Above the viewport: the selection becomes the first card.
        assert_eq!(reconcile_scroll(&heights, 1, 3, 9), 1);
        // Below: it becomes the last one.
        assert_eq!(reconcile_scroll(&heights, 7, 3, 9), 5);
        // A card taller than the viewport still gets scrolled to.
        assert_eq!(reconcile_scroll(&[3, 20, 3], 1, 0, 9), 1);
    }

    #[test]
    fn scroll_at_the_end_pulls_in_cards_from_above() {
        // A stale offset past the last card is clamped, then the list fills
        // the viewport from below.
        assert_eq!(reconcile_scroll(&[3; 10], 9, 42, 9), 7);
        assert_eq!(reconcile_scroll(&[2, 2, 2, 5], 3, 3, 9), 1);
        // Everything fits: no scroll at all.
        assert_eq!(reconcile_scroll(&[3, 3], 1, 1, 9), 0);
    }
}
