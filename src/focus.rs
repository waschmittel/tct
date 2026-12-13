//! The focus view's state (ADR-0039): a card's description read full screen,
//! with the read view's rendering. Positions are rows of the rendered text;
//! the renderer reports its geometry back through [`FocusView::layout`], so
//! input can scroll and jump without rendering.

use std::cell::Cell;

use ratatui::style::Color;

use crate::app::AppMode;
use crate::model::id::CardId;
use crate::outline::{self, Heading, Stop, TocPeek};
use crate::syntax::Tree;
use crate::text_units::DisplayCol;
use crate::ui::markdown::MarkdownRenderer;

/// What the last render laid out: the text width, the viewport's height and
/// how many rows the rendered text has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewLayout {
    pub width: DisplayCol,
    pub viewport: usize,
    pub rows: usize,
}

pub struct FocusView {
    /// The card read: by id, as a reload may move the board's selection.
    card: CardId,
    /// The reading line: the rendered row the viewport starts at — unless
    /// the end of the text is in view, then the viewport stops there while
    /// the reading line may lie further down (a heading jumped to).
    reading: usize,
    /// The base mode `Esc` returns to.
    back: AppMode,
    pub toc: TocPeek,
    pub layout: Cell<ViewLayout>,
}

/// A description's headings with the rendered row each one starts at, and
/// the rendered row every source row starts at.
pub struct ViewOutline {
    pub headings: Vec<Heading>,
    pub rows: Vec<usize>,
    pub starts: Vec<usize>,
}

impl ViewOutline {
    pub fn of(description: &str, width: DisplayCol) -> Self {
        let text = crate::tabs::expand(description);
        let headings = outline::headings(&Tree::parse(&text));
        // The accent changes no row.
        let starts = MarkdownRenderer::new(&text, width, Color::Reset)
            .render()
            .row_starts()
            .to_vec();
        let rows = headings.iter().map(|h| starts[h.row]).collect();
        Self {
            headings,
            rows,
            starts,
        }
    }

    /// The source row the rendered row `at` belongs to.
    pub fn source_row(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at).saturating_sub(1)
    }
}

impl FocusView {
    pub fn new(back: AppMode, card: CardId) -> Self {
        debug_assert!(back.is_base() && back != AppMode::Focus);
        Self {
            card,
            reading: 0,
            back,
            toc: TocPeek::default(),
            layout: Cell::default(),
        }
    }

    pub fn back(&self) -> AppMode {
        self.back.clone()
    }

    pub fn card(&self) -> &CardId {
        &self.card
    }

    pub fn reading(&self) -> usize {
        self.reading
    }

    fn max_top(&self) -> usize {
        let l = self.layout.get();
        l.rows.saturating_sub(l.viewport)
    }

    /// The rendered row at the top of the viewport.
    pub fn top(&self) -> usize {
        self.reading.min(self.max_top())
    }

    /// Scroll by `rows` (negative: up), from the viewport as shown.
    pub fn scroll(&mut self, rows: isize) {
        self.reading = self.top().saturating_add_signed(rows).min(self.max_top());
    }

    pub fn page(&self) -> isize {
        self.layout.get().viewport.max(1) as isize
    }

    pub fn home(&mut self) {
        self.reading = 0;
    }

    /// The last row is the reading line: the view shows the last page, the
    /// table of contents the last section.
    pub fn end(&mut self) {
        self.reading = self.layout.get().rows.saturating_sub(1);
    }

    /// The description's outline at the last render's width.
    pub fn outline(&self, description: &str) -> ViewOutline {
        ViewOutline::of(description, self.layout.get().width)
    }

    /// Jump to `stop`, as `PgUp`/`PgDn` do.
    pub fn jump(&mut self, stop: Stop, outline: &ViewOutline) {
        match stop {
            Stop::Heading(i) => self.reading = outline.rows[i],
            Stop::Start => self.home(),
            Stop::End => self.end(),
        }
    }

    /// Back from the editor: read on where its cursor was (`source_row`).
    pub fn follow(&mut self, description: &str, source_row: usize) {
        let outline = self.outline(description);
        self.reading = outline
            .starts
            .get(source_row)
            .or(outline.starts.last())
            .copied()
            .unwrap_or(0);
    }
}

#[cfg(test)]
mod tests;
