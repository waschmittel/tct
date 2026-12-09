//! tct's markdown dialect as one lossless syntax tree (ADR-0032). Every
//! consumer reads the same tree: the read view and the editor's highlighting
//! style its ranges, the PDF maps its blocks, the editor's structural edits
//! (lists, tables, alerts, footnotes) ask it what surrounds the cursor.
//!
//! Lossless: node spans are byte ranges into the unchanged text. Every line
//! has exactly one line node; the leaves under a line node tile it without
//! gaps; containers span their lines, the line breaks between them included.
//! Line syntax is in `line.rs` and `table.rs`, inline spans come from
//! `crate::inline_markup` (ADR-0029). Byte offsets become rows and char
//! columns only in [`Tree::position`] and [`Tree::offset`].
//!
//! The tree does not expand tabs (ADR-0030): the editor buffer never holds
//! one, and the read view and the PDF expand the stored text before parsing.

use std::borrow::Cow;
use std::ops::Range;

use crate::alert::Alert;
use crate::inline_markup::Mark;
pub use line::ListMarker;

mod inline;
pub mod line;
mod parse;
pub mod table;
#[cfg(test)]
mod tests;

/// What a node is. Containers hold blocks, line nodes hold one source line
/// (or, for a citation's body, the rest of one), the others are inside lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Document,

    // Containers.
    /// Fenced code: a `Fence` line, `CodeLine`s, the closing `Fence` (none
    /// when the block runs to the end).
    Code,
    /// A `>>>` multiline quote: `QuoteFence`, blocks, the closing `QuoteFence`
    /// (none when unclosed). Its blocks hold no tables and no alerts.
    Quote {
        alert: Option<Alert>,
    },
    /// A run of `CitationLine`s; an alert when its first line is `> [!kind]`.
    Citation {
        alert: Option<Alert>,
    },
    /// A pipe table: the header `TableRow`, the `DelimiterRow`, body rows.
    Table {
        matrix: bool,
    },
    /// A footnote definition: its `FootnoteStart` line and the blocks that
    /// continue it (lazy lines; indented paragraphs after blank lines).
    Footnote {
        label: String,
    },

    // Lines.
    Fence,
    CodeLine,
    /// `>>>`: a `Marker`, then an `AlertTag` if it opens an alert.
    QuoteFence,
    /// `Indent`, `Marker` (its `>`s and spaces, `depth` of them `>`), then an
    /// `AlertTag` (an alert's first line) or the rest as a line node
    /// (`Heading`, `ListItem`, `Paragraph`, `Blank`; none if empty).
    CitationLine {
        depth: usize,
    },
    /// `Marker` (hashes and a space), `Text`.
    Heading {
        level: u8,
    },
    /// `Indent`, `Marker` (with its space), `Text`.
    ListItem(ListMarker),
    /// `Marker` (indent, `[^label]:`), `Text`.
    FootnoteStart,
    /// `Text`: the whole line, leading whitespace included.
    Paragraph,
    /// Whitespace only (possibly empty).
    Blank,
    /// `Indent`, then `Pipe`s and the `Cell`s between them.
    TableRow {
        header: bool,
    },
    DelimiterRow,

    // Inside lines.
    Indent,
    Marker,
    /// `[!kind]` up to the line end.
    AlertTag(Alert),
    /// Inline text: `Plain`, `Span`, `FootnoteRef`.
    Text,
    /// A table cell's text between two pipes; inline like `Text`.
    Cell,
    Pipe,
    Plain,
    /// `Delim`, the content (one `Plain` for code; `Plain`s and
    /// `FootnoteRef`s otherwise), `Delim`.
    Span(Mark),
    Delim,
    FootnoteRef {
        label: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(u32);

impl NodeId {
    fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    /// Bytes of the tree's text.
    pub span: Range<usize>,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
}

/// A parsed description.
pub struct Tree<'a> {
    text: Cow<'a, str>,
    /// Byte range of every line, without its line break.
    rows: Vec<Range<usize>>,
    nodes: Vec<Node>,
    /// The line node of every row.
    row_nodes: Vec<NodeId>,
}

impl<'a> Tree<'a> {
    /// Parse `text`; its lines are split like `str::lines()` (a trailing
    /// line break adds no empty line).
    pub fn parse(text: &'a str) -> Self {
        let rows = text
            .lines()
            .map(|l| {
                let start = l.as_ptr() as usize - text.as_ptr() as usize;
                start..start + l.len()
            })
            .collect();
        parse::parse(Cow::Borrowed(text), rows)
    }

    /// Parse the editor's buffer: one row per line, empty lines included.
    pub fn from_lines<S: AsRef<str>>(lines: &[S]) -> Tree<'static> {
        let mut text = String::new();
        let mut rows = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            let start = text.len();
            text.push_str(line.as_ref());
            rows.push(start..text.len());
        }
        parse::parse(Cow::Owned(text), rows)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    pub fn kind(&self, id: NodeId) -> &Kind {
        &self.node(id).kind
    }

    pub fn span(&self, id: NodeId) -> Range<usize> {
        self.node(id).span.clone()
    }

    /// The text of a node.
    pub fn str(&self, id: NodeId) -> &str {
        &self.text[self.span(id)]
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).parent
    }

    /// `id`'s parent, its parent, … up to the document.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.parent(id), |&p| self.parent(p))
    }

    /// `id` and everything below it, in document order.
    pub fn descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![id];
        std::iter::from_fn(move || {
            let next = stack.pop()?;
            stack.extend(self.children(next).iter().rev());
            Some(next)
        })
    }

    /// Every node, in document order.
    pub fn walk(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.descendants(self.root())
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// The line node of `row`.
    pub fn row(&self, row: usize) -> NodeId {
        self.row_nodes[row]
    }

    pub fn row_str(&self, row: usize) -> &str {
        &self.text[self.rows[row].clone()]
    }

    /// The rows a node covers.
    pub fn rows_of(&self, id: NodeId) -> Range<usize> {
        if self.rows.is_empty() {
            return 0..0;
        }
        let span = self.span(id);
        let first = self.row_at(span.start);
        let last = self.row_at(span.end.saturating_sub(1).max(span.start));
        first..last + 1
    }

    /// The row holding byte `at` (a line break counts to the line it ends).
    fn row_at(&self, at: usize) -> usize {
        self.rows
            .partition_point(|r| r.end < at)
            .min(self.rows.len().saturating_sub(1))
    }

    /// The innermost node around `row`'s line node (itself included) that
    /// `pred` accepts.
    pub fn enclosing(&self, row: usize, pred: impl Fn(&Kind) -> bool) -> Option<NodeId> {
        let id = self.row(row);
        std::iter::once(id)
            .chain(self.ancestors(id))
            .find(|&n| pred(self.kind(n)))
    }

    /// Is `row` fenced code, its fences included?
    pub fn in_code(&self, row: usize) -> bool {
        matches!(self.kind(self.row(row)), Kind::Fence | Kind::CodeLine)
    }

    /// [`Tree::in_code`] for every row.
    pub fn code_rows(&self) -> Vec<bool> {
        (0..self.row_count()).map(|r| self.in_code(r)).collect()
    }

    /// Is `row` inside a `>>>` quote (its fences included)?
    pub fn in_quote(&self, row: usize) -> bool {
        self.enclosing(row, |k| matches!(k, Kind::Quote { .. }))
            .is_some()
    }

    /// The footnote references outside definitions, in document order.
    pub fn references(&self) -> impl Iterator<Item = (NodeId, &str)> + '_ {
        self.walk().filter_map(move |id| match self.kind(id) {
            Kind::FootnoteRef { label } => Some((id, label.as_str())),
            _ => None,
        })
    }

    /// The footnote definitions, in document order.
    pub fn footnotes(&self) -> impl Iterator<Item = (NodeId, &str)> + '_ {
        self.walk().filter_map(move |id| match self.kind(id) {
            Kind::Footnote { label } => Some((id, label.as_str())),
            _ => None,
        })
    }

    /// Is `id` part of a footnote definition?
    pub fn in_footnote(&self, id: NodeId) -> bool {
        self.ancestors(id)
            .any(|a| matches!(self.kind(a), Kind::Footnote { .. }))
    }

    /// Byte `at` as (row, char column) — the editor's cursor unit.
    pub fn position(&self, at: usize) -> (usize, usize) {
        let row = self.row_at(at);
        let start = self.rows.get(row).map_or(0, |r| r.start);
        (row, self.text[start..at].chars().count())
    }

    /// (row, char column) as a byte offset; a column past the end is the end.
    pub fn offset(&self, row: usize, col: usize) -> usize {
        let range = self.rows[row].clone();
        self.text[range.clone()]
            .char_indices()
            .nth(col)
            .map_or(range.end, |(i, _)| range.start + i)
    }
}
