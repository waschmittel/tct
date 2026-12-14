//! The focus view's state (ADR-0039): a card's description read full screen,
//! with the read view's rendering. Positions are rows of the rendered text;
//! the renderer reports its geometry back through [`FocusView::layout`], so
//! input can scroll and jump without rendering. Find runs the editor's
//! search ([`FindState`]) over the text the view lays out; the current match
//! is the view's only marker of a place (ADR-0040).

use std::cell::Cell;
use std::ops::Range;

use ratatui::style::Color;

use crate::app::AppMode;
use crate::insert::markdown_editor::find::{FindFocus, FindHistory, FindState, MatchSpan};
use crate::model::id::CardId;
use crate::outline::{self, Heading, Stop, TocPeek};
use crate::syntax::Tree;
use crate::text_units::{DisplayCol, Pos};
use crate::ui::markdown::{MarkdownRenderer, Rendered};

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
    /// the reading line may lie further down (a heading jumped to). A cell,
    /// as the render applies a pending [`FocusView::reveal`].
    reading: Cell<usize>,
    /// A rendered row to bring into view (the current match): applied by
    /// the next render, which knows the viewport the bar and the notes leave.
    reveal: Cell<Option<usize>>,
    /// The base mode `Esc` returns to.
    back: AppMode,
    pub toc: TocPeek,
    pub layout: Cell<ViewLayout>,
    /// The search: its matches stay marked after the bar closes, until
    /// `Esc` clears them.
    find: Option<FindState>,
    /// Whether the Find bar is open and takes the keys.
    find_bar: bool,
    /// The last query and options, for `n`/`N` and the next `Ctrl+F`.
    find_history: FindHistory,
}

/// A description's headings with the rendered row each one starts at, the
/// rendered row every source row starts at, and the rendering itself.
pub struct ViewOutline {
    pub headings: Vec<Heading>,
    pub rows: Vec<usize>,
    pub starts: Vec<usize>,
    pub rendered: Rendered,
}

impl ViewOutline {
    pub fn of(description: &str, width: DisplayCol) -> Self {
        let text = crate::tabs::expand(description);
        let headings = outline::headings(&Tree::parse(&text));
        // The accent changes no row.
        let rendered = MarkdownRenderer::new(&text, width, Color::Reset).render();
        let starts = rendered.row_starts().to_vec();
        let rows = headings.iter().map(|h| starts[h.row]).collect();
        Self {
            headings,
            rows,
            starts,
            rendered,
        }
    }

    /// The notes to show under rendered rows `rows` (the viewport): the
    /// footnotes referenced there, unless their definition is wholly among
    /// them — each as the rendered rows of its definition, trailing blank
    /// rows dropped, in the order first referenced.
    pub fn notes(&self, rows: Range<usize>) -> Vec<Range<usize>> {
        let texts = self.rendered.texts();
        let lines = self.rendered.lines();
        let tree = Tree::from_lines(texts);
        let row_end = |row: usize| self.starts.get(row + 1).copied().unwrap_or(lines.len());
        let blank = |r: usize| lines[r].spans.iter().all(|s| s.content.trim().is_empty());
        let defs: Vec<(&str, Range<usize>)> = tree
            .footnotes()
            .map(|(id, label)| {
                let src = tree.rows_of(id);
                let (start, mut end) = (self.starts[src.start], row_end(src.end - 1));
                while end > start + 1 && blank(end - 1) {
                    end -= 1;
                }
                (label, start..end)
            })
            .collect();
        let mut out: Vec<Range<usize>> = Vec::new();
        for (id, label) in tree.references() {
            let at = tree.position(tree.span(id).start);
            let byte = at.col.byte_in(&texts[at.row]);
            let cells = self.rendered.cells(at.row, byte..byte + tree.str(id).len());
            let Some(&(row, _)) = cells.first() else {
                continue;
            };
            let Some((_, def)) = defs.iter().find(|(l, _)| *l == label) else {
                continue;
            };
            let shown = rows.start <= def.start && def.end <= rows.end;
            if rows.contains(&row) && !shown && !out.contains(def) {
                out.push(def.clone());
            }
        }
        out
    }

    /// The rendered row a match starts on.
    fn row_of(&self, span: MatchSpan) -> usize {
        self.rendered
            .cells(span.row, span.start_byte..span.end_byte)
            .first()
            .map_or(0, |&(row, _)| row)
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
            reading: Cell::new(0),
            reveal: Cell::new(None),
            back,
            toc: TocPeek::default(),
            layout: Cell::default(),
            find: None,
            find_bar: false,
            find_history: FindHistory::default(),
        }
    }

    pub fn back(&self) -> AppMode {
        self.back.clone()
    }

    pub fn card(&self) -> &CardId {
        &self.card
    }

    pub fn reading(&self) -> usize {
        self.reading.get()
    }

    /// Move the reading line; a pending reveal is dropped.
    fn set_reading(&mut self, row: usize) {
        self.reveal.set(None);
        self.reading.set(row);
    }

    fn max_top(&self) -> usize {
        let l = self.layout.get();
        l.rows.saturating_sub(l.viewport)
    }

    /// The rendered row at the top of the viewport.
    pub fn top(&self) -> usize {
        self.reading.get().min(self.max_top())
    }

    /// Scroll by `rows` (negative: up), from the viewport as shown.
    pub fn scroll(&mut self, rows: isize) {
        self.set_reading(self.top().saturating_add_signed(rows).min(self.max_top()));
    }

    pub fn page(&self) -> isize {
        self.layout.get().viewport.max(1) as isize
    }

    pub fn home(&mut self) {
        self.set_reading(0);
    }

    /// The last row is the reading line: the view shows the last page, the
    /// table of contents the last section.
    pub fn end(&mut self) {
        self.set_reading(self.layout.get().rows.saturating_sub(1));
    }

    /// The description's outline at the last render's width.
    pub fn outline(&self, description: &str) -> ViewOutline {
        ViewOutline::of(description, self.layout.get().width)
    }

    /// Jump to `stop`, as `PgUp`/`PgDn` do.
    pub fn jump(&mut self, stop: Stop, outline: &ViewOutline) {
        match stop {
            Stop::Heading(i) => self.set_reading(outline.rows[i]),
            Stop::Start => self.home(),
            Stop::End => self.end(),
        }
    }

    /// The search, while its matches are marked.
    pub fn find(&self) -> Option<&FindState> {
        self.find.as_ref()
    }

    /// Whether the Find bar is open: it takes the keys.
    pub fn find_bar(&self) -> bool {
        self.find_bar && self.find.is_some()
    }

    /// `Ctrl+F` / `/`: open the bar on the last query, searching on from the
    /// top of the viewport — or, open, focus its query.
    pub fn open_find(&mut self, description: &str) {
        self.find_bar = true;
        if let Some(find) = &mut self.find {
            find.focus = FindFocus::Query;
            return;
        }
        let outline = self.outline(description);
        let h = &self.find_history;
        let anchor = Pos::line_start(outline.source_row(self.top()));
        let state = FindState::open(
            &h.query,
            "",
            false,
            false,
            h.case_sensitive,
            h.use_regex,
            anchor,
        );
        self.find = Some(state);
        self.refind(description);
    }

    /// `Esc` in the bar: close it; the matches stay marked.
    pub fn close_find_bar(&mut self) {
        self.find_bar = false;
    }

    /// `Esc` with the bar closed: unmark the matches.
    pub fn clear_find(&mut self) {
        self.find_bar = false;
        self.find = None;
    }

    /// The open search, to edit its query and options; call
    /// [`FocusView::refind`] after a change.
    pub fn find_mut(&mut self) -> Option<&mut FindState> {
        self.find.as_mut()
    }

    /// Search again after the query or an option changed: the first match
    /// from where the search stands comes into view.
    pub fn refind(&mut self, description: &str) {
        let outline = self.outline(description);
        let Some(find) = &mut self.find else { return };
        self.find_history.remember(find);
        if let Some(span) = find.search(outline.rendered.texts()) {
            self.reveal(&outline, span);
        }
    }

    /// The next (`forward`) or previous match comes into view, wrapping
    /// around. Without a search, the last one is repeated from the top of
    /// the viewport (`n`/`N`, `F3` as in the editor). Whether there is one.
    pub fn find_step(&mut self, description: &str, forward: bool) -> bool {
        let outline = self.outline(description);
        let texts = outline.rendered.texts();
        let span = match &mut self.find {
            Some(find) => {
                // The text may have changed (a reload): search it again,
                // on from the current match.
                find.search(texts);
                find.step(texts, forward)
            }
            None if !self.find_history.query.is_empty() => {
                let h = &self.find_history;
                let anchor = Pos::line_start(outline.source_row(self.top()));
                let mut find = FindState::open(
                    &h.query,
                    "",
                    false,
                    false,
                    h.case_sensitive,
                    h.use_regex,
                    anchor,
                );
                let first = find.search(texts);
                let span = if forward {
                    first
                } else {
                    find.step(texts, false)
                };
                self.find = Some(find);
                span
            }
            None => None,
        };
        let Some(span) = span else { return false };
        self.reveal(&outline, span);
        true
    }

    /// Bring `span` into view: now, and again by the next render
    /// ([`FocusView::apply_reveal`]).
    fn reveal(&mut self, outline: &ViewOutline, span: MatchSpan) {
        self.reveal.set(Some(outline.row_of(span)));
        self.apply_reveal();
    }

    /// Scroll as little as needed for the row to reveal to be in the
    /// viewport the last [`FocusView::layout`] has, as the editor's viewport
    /// follows its cursor. The render calls it once it knows the viewport,
    /// then [`FocusView::end_reveal`].
    pub fn apply_reveal(&self) {
        let Some(row) = self.reveal.get() else { return };
        let (top, height) = (self.top(), self.layout.get().viewport.max(1));
        if row < top {
            self.reading.set(row);
        } else if row >= top + height {
            self.reading.set(row + 1 - height);
        }
    }

    pub fn end_reveal(&self) {
        self.reveal.set(None);
    }

    /// Back from the editor: read on where its cursor was (`source_row`).
    pub fn follow(&mut self, description: &str, source_row: usize) {
        let outline = self.outline(description);
        let row = outline
            .starts
            .get(source_row)
            .or(outline.starts.last())
            .copied()
            .unwrap_or(0);
        self.set_reading(row);
    }
}

#[cfg(test)]
mod tests;
