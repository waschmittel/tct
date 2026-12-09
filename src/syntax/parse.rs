//! The block parser: one pass over the rows, the open containers on the
//! call stack. A container's `blocks` loop stops at the row that ends it
//! (`Parser::ends`); the caller then closes it.
//!
//! Precedence, as the read view has always drawn it: a code fence beats
//! everything (code runs to the next fence, through quotes), then `>>>`
//! quote fences, citation lines, tables, footnote definitions, and finally
//! the plain lines (headings, list items, blank lines, paragraphs).

use std::borrow::Cow;
use std::ops::Range;

use super::inline::inline;
use super::line::{
    citation_marker_len, closes_quote, fence_alert, footnote_start, heading, is_blank, is_fence,
    is_indented, is_quote_fence, list_marker, quote_alert, starts_block,
};
use super::table::{delimiter_aligns, is_matrix_header, is_table_line, pipe_offsets};
use super::{Kind, Node, NodeId, Tree};

pub(super) fn parse(text: Cow<'_, str>, rows: Vec<Range<usize>>) -> Tree<'_> {
    let mut parser = Parser {
        text: &text,
        rows: &rows,
        nodes: Vec::new(),
        row_nodes: vec![None; rows.len()],
    };
    let root = parser.push(Kind::Document, 0..text.len(), None);
    let end = parser.blocks(root, Ctx::default(), 0);
    debug_assert_eq!(end, rows.len(), "the document ends nowhere early");
    let Parser {
        nodes, row_nodes, ..
    } = parser;
    let row_nodes = row_nodes
        .into_iter()
        .map(|id| id.expect("every row has a line node"))
        .collect();
    Tree {
        text,
        rows,
        nodes,
        row_nodes,
    }
}

/// What the open containers allow and where they end.
#[derive(Clone, Copy, Default)]
struct Ctx {
    /// Inside a `>>>` quote: no tables, no alerts; a bare `>>>` ends it.
    quote: bool,
    /// Inside a footnote definition, which ends where its rules say.
    footnote: bool,
}

pub(super) struct Parser<'t> {
    pub(super) text: &'t str,
    rows: &'t [Range<usize>],
    nodes: Vec<Node>,
    row_nodes: Vec<Option<NodeId>>,
}

impl<'t> Parser<'t> {
    pub(super) fn push(
        &mut self,
        kind: Kind,
        span: Range<usize>,
        parent: Option<NodeId>,
    ) -> NodeId {
        let id = NodeId(u32::try_from(self.nodes.len()).expect("fewer than 2^32 nodes"));
        self.nodes.push(Node {
            kind,
            span,
            parent,
            children: Vec::new(),
        });
        if let Some(parent) = parent {
            self.nodes[parent.index()].children.push(id);
        }
        id
    }

    /// A leaf; empty ones are left out.
    pub(super) fn leaf(&mut self, kind: Kind, span: Range<usize>, parent: NodeId) {
        if !span.is_empty() {
            self.push(kind, span, Some(parent));
        }
    }

    /// A container; [`Parser::close`] sets its span from its children.
    fn open(&mut self, kind: Kind, parent: NodeId) -> NodeId {
        self.push(kind, 0..0, Some(parent))
    }

    fn close(&mut self, id: NodeId) {
        let children = &self.nodes[id.index()].children;
        let first = self.nodes[children[0].index()].span.start;
        let last = self.nodes[children[children.len() - 1].index()].span.end;
        self.nodes[id.index()].span = first..last;
    }

    fn line(&self, row: usize) -> &'t str {
        &self.text[self.rows[row].clone()]
    }

    /// The line node of `row`.
    fn line_node(&mut self, kind: Kind, row: usize, parent: NodeId) -> NodeId {
        let id = self.push(kind, self.rows[row].clone(), Some(parent));
        self.row_nodes[row] = Some(id);
        id
    }

    /// Blocks into `parent` from `row` until its end; returns the row after.
    fn blocks(&mut self, parent: NodeId, ctx: Ctx, mut row: usize) -> usize {
        while row < self.rows.len() && !self.ends(ctx, row) {
            row = self.block(parent, ctx, row);
        }
        row
    }

    /// Does `row` end the innermost container (`ctx`)?
    fn ends(&self, ctx: Ctx, row: usize) -> bool {
        (ctx.quote && closes_quote(self.line(row))) || (ctx.footnote && self.ends_footnote(row))
    }

    /// A footnote definition goes on with lazy lines and, across blank lines,
    /// with paragraphs indented by four spaces; a fence, a quote fence,
    /// another definition and unindented block starts end it.
    fn ends_footnote(&self, row: usize) -> bool {
        let line = self.line(row);
        if is_blank(line) {
            let next = (row + 1..self.rows.len()).find(|&k| !is_blank(self.line(k)));
            return !next.is_some_and(|k| is_indented(self.line(k)) && !self.ends_footnote(k));
        }
        is_fence(line)
            || is_quote_fence(line)
            || footnote_start(line).is_some()
            || (!is_indented(line) && starts_block(line))
    }

    /// The block starting at `row`; returns the row after it.
    fn block(&mut self, parent: NodeId, ctx: Ctx, row: usize) -> usize {
        let line = self.line(row);
        if is_fence(line) {
            return self.code(parent, row);
        }
        if !ctx.quote && is_quote_fence(line) {
            return self.quote(parent, row);
        }
        if citation_marker_len(line.trim_start()).is_some() {
            return self.citation(parent, ctx, row);
        }
        if !ctx.quote
            && is_table_line(line)
            && row + 1 < self.rows.len()
            && delimiter_aligns(self.line(row + 1)).is_some()
        {
            return self.table(parent, row);
        }
        if let Some((label, marker)) = footnote_start(line) {
            return self.footnote(parent, ctx, row, label, marker);
        }
        self.plain_line(parent, self.rows[row].clone(), Some(row));
        row + 1
    }

    /// A fence, the code up to the next fence (or the end), that fence.
    fn code(&mut self, parent: NodeId, row: usize) -> usize {
        let id = self.open(Kind::Code, parent);
        self.line_node(Kind::Fence, row, id);
        let mut row = row + 1;
        while row < self.rows.len() && !is_fence(self.line(row)) {
            self.line_node(Kind::CodeLine, row, id);
            row += 1;
        }
        if row < self.rows.len() {
            self.line_node(Kind::Fence, row, id);
            row += 1;
        }
        self.close(id);
        row
    }

    /// `>>>` (or `>>> [!kind]`), blocks, a bare `>>>` (or the end).
    fn quote(&mut self, parent: NodeId, row: usize) -> usize {
        let alert = fence_alert(self.line(row));
        let id = self.open(Kind::Quote { alert }, parent);
        self.quote_fence(id, row, alert);
        let ctx = Ctx {
            quote: true,
            footnote: false,
        };
        let mut row = self.blocks(id, ctx, row + 1);
        if row < self.rows.len() {
            self.quote_fence(id, row, None);
            row += 1;
        }
        self.close(id);
        row
    }

    fn quote_fence(&mut self, parent: NodeId, row: usize, alert: Option<crate::alert::Alert>) {
        let node = self.line_node(Kind::QuoteFence, row, parent);
        let range = self.rows[row].clone();
        let line = self.line(row);
        let tag = alert.map(|alert| {
            let tag = line.trim_start()[">>>".len()..].trim_start();
            (alert, range.start + line.len() - tag.len())
        });
        let marker_end = tag.map_or(range.end, |(_, start)| start);
        self.leaf(Kind::Marker, range.start..marker_end, node);
        if let Some((alert, start)) = tag {
            self.leaf(Kind::AlertTag(alert), start..range.end, node);
        }
    }

    /// Consecutive citation lines. A tag on the first one makes the run an
    /// alert (not inside a `>>>` quote).
    fn citation(&mut self, parent: NodeId, ctx: Ctx, first: usize) -> usize {
        let alert = if ctx.quote {
            None
        } else {
            quote_alert(self.line(first))
        };
        let id = self.open(Kind::Citation { alert }, parent);
        let mut row = first;
        while row < self.rows.len() && (row == first || !self.ends(ctx, row)) {
            let line = self.line(row);
            let trimmed = line.trim_start();
            let Some(marker) = citation_marker_len(trimmed) else {
                break;
            };
            let depth = trimmed[..marker].matches('>').count();
            let node = self.line_node(Kind::CitationLine { depth }, row, id);
            let range = self.rows[row].clone();
            let indent = range.start + line.len() - trimmed.len();
            let text = indent + marker;
            self.leaf(Kind::Indent, range.start..indent, node);
            self.leaf(Kind::Marker, indent..text, node);
            match alert {
                Some(alert) if row == first => {
                    self.leaf(Kind::AlertTag(alert), text..range.end, node)
                }
                _ if text < range.end => {
                    self.plain_line(node, text..range.end, None);
                }
                _ => {}
            }
            row += 1;
        }
        self.close(id);
        row
    }

    /// A header row, the delimiter row, and the table lines after them.
    fn table(&mut self, parent: NodeId, first: usize) -> usize {
        let end = (first..self.rows.len())
            .find(|&r| !is_table_line(self.line(r)))
            .unwrap_or(self.rows.len());
        let matrix = is_matrix_header(self.line(first));
        let id = self.open(Kind::Table { matrix }, parent);
        for row in first..end {
            if row == first + 1 {
                self.line_node(Kind::DelimiterRow, row, id);
                continue;
            }
            let header = row == first;
            let node = self.line_node(Kind::TableRow { header }, row, id);
            let range = self.rows[row].clone();
            let line = self.line(row);
            let mut at = range.start + line.len() - line.trim_start().len();
            self.leaf(Kind::Indent, range.start..at, node);
            for pipe in pipe_offsets(line) {
                let pipe = range.start + pipe;
                if at < pipe {
                    self.text_node(Kind::Cell, at..pipe, node);
                }
                self.leaf(Kind::Pipe, pipe..pipe + 1, node);
                at = pipe + 1;
            }
            if at < range.end {
                self.text_node(Kind::Cell, at..range.end, node);
            }
        }
        self.close(id);
        end
    }

    /// A definition's first line and the blocks that continue it.
    fn footnote(
        &mut self,
        parent: NodeId,
        ctx: Ctx,
        row: usize,
        label: String,
        marker: usize,
    ) -> usize {
        let id = self.open(Kind::Footnote { label }, parent);
        let node = self.line_node(Kind::FootnoteStart, row, id);
        let range = self.rows[row].clone();
        let text = range.start + marker;
        self.leaf(Kind::Marker, range.start..text, node);
        self.text_node(Kind::Text, text..range.end, node);
        let ctx = Ctx {
            footnote: true,
            ..ctx
        };
        let row = self.blocks(id, ctx, row + 1);
        self.close(id);
        row
    }

    /// A heading, list item, blank line or paragraph over `range`: a whole
    /// row (`Some(row)`), or the rest of a citation line.
    fn plain_line(&mut self, parent: NodeId, range: Range<usize>, row: Option<usize>) {
        let line = &self.text[range.clone()];
        let trimmed = line.trim_start();
        let indent = range.start + line.len() - trimmed.len();
        let (kind, marker) = if is_blank(line) {
            (Kind::Blank, None)
        } else if let Some((level, len)) = heading(line) {
            (
                Kind::Heading { level },
                Some(range.start..range.start + len),
            )
        } else if let Some((marker, len)) = list_marker(trimmed) {
            (Kind::ListItem(marker), Some(indent..indent + len))
        } else {
            (Kind::Paragraph, None)
        };
        let node = match row {
            Some(row) => self.line_node(kind.clone(), row, parent),
            None => self.push(kind.clone(), range.clone(), Some(parent)),
        };
        match (kind, marker) {
            (Kind::Blank, _) => {}
            (_, Some(marker)) => {
                self.leaf(Kind::Indent, range.start..marker.start, node);
                self.leaf(Kind::Marker, marker.clone(), node);
                self.text_node(Kind::Text, marker.end..range.end, node);
            }
            (_, None) => self.text_node(Kind::Text, range, node),
        }
    }

    /// Inline text (`Text`, `Cell`); kept even when empty, so every heading,
    /// item and definition has one.
    fn text_node(&mut self, kind: Kind, range: Range<usize>, parent: NodeId) {
        let id = self.push(kind, range.clone(), Some(parent));
        inline(self, id, range);
    }
}
