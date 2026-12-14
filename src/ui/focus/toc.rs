//! The outline (ADR-0039): headings indented by level, the current one in
//! the accent color and bold, its ancestors bold — no background. Pinned
//! beside the focus mode's text, or as a panel over the left side while
//! navigating. It scrolls like the text: in the text's viewport rows, the
//! dimmed fringes around them showing the headings beyond; a thumb-only
//! scroll bar when it is taller than the viewport.

use std::cell::Cell;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::super::card_detail;
use crate::outline::{self, Heading};
use crate::term_caps::TermCaps;
use crate::text_units::{self, DisplayCol};

/// The list's width: its widest entry, within these bounds.
const MIN_WIDTH: u16 = 16;
const MAX_WIDTH: u16 = 32;
/// Indent per heading level below the shallowest.
const INDENT: usize = 2;
/// The panel's separator: a dashed line, quieter than a solid one.
const SEPARATOR: &str = "┊";
const SEPARATOR_COLOR: Color = Color::Rgb(70, 70, 70);

fn indent(headings: &[Heading], heading: &Heading) -> usize {
    let top = headings.iter().map(|h| h.level).min().unwrap_or(1);
    INDENT * usize::from(heading.level - top)
}

/// The list's width for `headings`.
pub fn width(headings: &[Heading]) -> u16 {
    let widest = headings
        .iter()
        .map(|h| indent(headings, h) + DisplayCol::of(&h.title).get())
        .max()
        .unwrap_or(0);
    u16::try_from(widest)
        .unwrap_or(MAX_WIDTH)
        .clamp(MIN_WIDTH, MAX_WIDTH)
}

/// An outline to draw: the headings, the current one, the scroll offset
/// kept across renders (so a tall list moves little between jumps).
pub struct Toc<'a> {
    pub headings: &'a [Heading],
    pub current: Option<usize>,
    pub scroll: &'a Cell<usize>,
    pub accent: Color,
    pub caps: &'a TermCaps,
}

impl Toc<'_> {
    /// The list in the viewport rows `area`, scrolled so the current heading
    /// stays in them, with `fringe` dimmed rows above and below showing the
    /// headings beyond — empty past either end, as the text's fringes; when
    /// it does not fit, a scroll bar in column `bar_x`.
    pub fn render_list(&self, frame: &mut Frame, area: Rect, fringe: u16, bar_x: Option<u16>) {
        let (headings, current) = (self.headings, self.current);
        let height = usize::from(area.height);
        let top = outline::scroll(self.scroll.get(), current, headings.len(), height);
        self.scroll.set(top);
        let ancestors = current
            .map(|c| outline::ancestors(headings, c))
            .unwrap_or_default();
        let lines: Vec<Line> = headings
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let style = if Some(i) == current {
                    Style::default()
                        .fg(self.accent)
                        .add_modifier(Modifier::BOLD)
                } else if ancestors.contains(&i) {
                    Style::default().add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                let pad = indent(headings, h);
                let room = DisplayCol::from(area.width).saturating_sub(DisplayCol::new(pad));
                Line::from(vec![
                    Span::raw(" ".repeat(pad)),
                    Span::styled(text_units::truncate(&h.title, room), style),
                ])
            })
            .collect();
        let shown: Vec<Line> = lines.iter().skip(top).take(height).cloned().collect();
        frame.render_widget(Paragraph::new(shown), area);
        super::render_fringes(
            frame,
            self.caps,
            (&lines, Style::default()),
            top,
            area,
            fringe,
        );

        if let Some(x) = bar_x
            && headings.len() > height
            && x < frame.area().right()
        {
            let max_top = headings.len() - height;
            card_detail::render_scrollbar(
                frame,
                Rect::new(x, area.y, 1, area.height),
                max_top + 1,
                top,
                Color::DarkGray,
                self.caps.scrollbar_thumb(),
            );
        }
    }

    /// The list as a panel over the left side of `area`: a cleared column
    /// one space in, its scroll bar, then a dashed separator. The list
    /// itself takes the rows of `viewport` and the `fringe` rows around it.
    pub fn render_panel(&self, frame: &mut Frame, area: Rect, viewport: Rect, fringe: u16) {
        let list_w = width(self.headings).min(area.width.saturating_sub(3));
        if list_w == 0 || area.height == 0 {
            return;
        }
        let panel = Rect::new(area.x, area.y, list_w + 3, area.height);
        frame.render_widget(Clear, panel);
        let list = Rect::new(area.x + 1, viewport.y, list_w, viewport.height);
        self.render_list(frame, list, fringe, Some(list.right()));
        let separator = Rect::new(panel.right() - 1, area.y, 1, area.height);
        // The console font has no dashed line.
        let (glyph, color) = if self.caps.rich_glyphs {
            (SEPARATOR, SEPARATOR_COLOR)
        } else {
            ("│", Color::DarkGray)
        };
        let bar = vec![Line::raw(glyph); usize::from(area.height)];
        frame.render_widget(
            Paragraph::new(bar).style(Style::default().fg(color)),
            separator,
        );
    }
}
