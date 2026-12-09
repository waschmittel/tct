//! Markdown classification: the syntax tree (`crate::syntax`, ADR-0032) as
//! styled byte ranges of every source line over its unchanged text. The read
//! view lays these out (wrapping, same-width glyph substitution, ADR-0015);
//! the editor applies them to its buffer as is (ADR-0028).

use std::ops::Range;

use ratatui::style::{Color, Modifier, Style};

use super::inline::{MARKER, footnote_style, text_runs};
use super::table::table_row_runs;
use crate::alert::Alert;
use crate::syntax::line::hanging_indent;
use crate::syntax::{Kind, NodeId, Tree};

/// A styled byte range of one source line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub range: Range<usize>,
    pub style: Style,
    pub glyph: Glyph,
}

impl Run {
    pub(super) fn text(range: Range<usize>, style: Style) -> Self {
        Self::glyph(range, style, Glyph::Text)
    }

    pub(super) fn glyph(range: Range<usize>, style: Style, glyph: Glyph) -> Self {
        Self {
            range,
            style,
            glyph,
        }
    }
}

/// What the read view draws for a run; the editor always shows the source.
/// Substitutes keep the width (ADR-0015).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    /// The source text.
    Text,
    /// One space per byte: indents (tabs included), a matrix's outer pipes.
    Blank,
    /// A table cell border, drawn `│`.
    Pipe,
    /// A table's delimiter row, drawn as a box-drawing rule.
    Rule { matrix: bool },
    /// An alert tag (`[!note]`), drawn as the kind in capitals.
    AlertTag(Alert),
}

/// How the read view lays out a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Layout {
    /// As is, never wrapped: fences, table rows.
    Verbatim,
    /// A line inside a code block: indented by two, never wrapped.
    Code,
    /// Word-wrapped; continuation lines hang at `indent`.
    Wrap { indent: usize },
}

/// One classified source line. Its runs cover the line in order, without
/// gaps or overlaps (empty runs may occur).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StyledLine {
    pub runs: Vec<Run>,
    pub layout: Layout,
}

/// Classify every source line; one entry per line.
pub(crate) fn classify(lines: &[&str], accent: Color) -> Vec<StyledLine> {
    let tree = Tree::from_lines(lines);
    (0..tree.row_count())
        .map(|row| styled_line(&tree, row, accent))
        .collect()
}

const FENCE: Style = Style::new().fg(Color::DarkGray);
const CODE: Style = Style::new().fg(Color::Green);

/// The runs of `row`, relative to its start, and its layout.
pub(super) fn styled_line(tree: &Tree, row: usize, accent: Color) -> StyledLine {
    let id = tree.row(row);
    let len = tree.row_str(row).len();
    let parent = tree.parent(id).expect("a line has a container");
    let styled = |runs, layout| StyledLine { runs, layout };
    let quote = quote_of(tree, id);
    match tree.kind(id) {
        Kind::Fence => styled(vec![Run::text(0..len, FENCE)], Layout::Verbatim),
        Kind::CodeLine => styled(vec![Run::text(0..len, CODE)], Layout::Code),
        Kind::QuoteFence => styled(quote_fence_runs(tree, id), Layout::Verbatim),
        Kind::TableRow { .. } | Kind::DelimiterRow => {
            styled(table_row_runs(tree, id), Layout::Verbatim)
        }
        // A `>>>` quote shows its lines as they are, in its color.
        _ if let Some(alert) = quote => {
            let style = Style::default()
                .fg(quote_color(alert))
                .add_modifier(Modifier::ITALIC);
            styled(vec![Run::text(0..len, style)], Layout::Wrap { indent: 0 })
        }
        kind => {
            let runs = match kind {
                Kind::CitationLine { .. } => match tree.kind(parent) {
                    Kind::Citation { alert: Some(alert) } => alert_citation_runs(tree, id, *alert),
                    _ => citation_runs(tree, id),
                },
                Kind::Heading { .. } => heading_runs(tree, id, accent),
                Kind::ListItem(_) => list_item_runs(tree, id, accent),
                Kind::FootnoteStart => footnote_start_runs(tree, id),
                _ => line_text_runs(tree, id),
            };
            // As the editor's soft wrap computes it, per line.
            let indent = hanging_indent(tree.row_str(row));
            styled(runs, Layout::Wrap { indent })
        }
    }
}

/// The alert (or `None`) of the `>>>` quote around a line, if there is one.
fn quote_of(tree: &Tree, id: NodeId) -> Option<Option<Alert>> {
    tree.ancestors(id).find_map(|a| match tree.kind(a) {
        Kind::Quote { alert } => Some(*alert),
        _ => None,
    })
}

/// Quotes are yellow; alerts take their kind's color.
fn quote_color(alert: Option<Alert>) -> Color {
    alert.map_or(Color::Yellow, Alert::tui_color)
}

/// `id`'s children as ranges relative to the start of its line.
pub(super) fn local(tree: &Tree, id: NodeId) -> Range<usize> {
    let start = tree.span(tree.row(tree.rows_of(id).start)).start;
    let span = tree.span(id);
    span.start - start..span.end - start
}

/// The child of `id` of the given kind.
pub(super) fn child(tree: &Tree, id: NodeId, kind: &Kind) -> Option<NodeId> {
    tree.children(id)
        .iter()
        .copied()
        .find(|&c| tree.kind(c) == kind)
}

/// The indent (empty if none) and marker ranges of a line, relative to it.
fn indent_and_marker(tree: &Tree, id: NodeId) -> (Range<usize>, Range<usize>) {
    let line = local(tree, id);
    let marker = child(tree, id, &Kind::Marker).map_or(line.start..line.start, |m| local(tree, m));
    (line.start..marker.start, marker)
}

/// A `>>>` line in the quote's color; an opening `>>> [!kind]` has its tag
/// drawn as the kind.
fn quote_fence_runs(tree: &Tree, id: NodeId) -> Vec<Run> {
    let alert = quote_of(tree, id).flatten();
    let color = Style::default().fg(quote_color(alert));
    let line = local(tree, id);
    match tree.children(id).iter().find_map(|&c| match tree.kind(c) {
        Kind::AlertTag(alert) => Some((c, *alert)),
        _ => None,
    }) {
        Some((tag, alert)) => {
            let tag = local(tree, tag);
            vec![
                Run::text(line.start..tag.start, color),
                Run::glyph(
                    tag,
                    color.add_modifier(Modifier::BOLD),
                    Glyph::AlertTag(alert),
                ),
            ]
        }
        None => vec![Run::text(line, color)],
    }
}

/// A `>` line of an alert: the indent blank, then the marker and the text in
/// the alert's color — on the first line the tag, drawn as the kind.
fn alert_citation_runs(tree: &Tree, id: NodeId, alert: Alert) -> Vec<Run> {
    let color = Style::default().fg(alert.tui_color());
    let (indent, marker) = indent_and_marker(tree, id);
    let text = marker.end..local(tree, id).end;
    let title = tree
        .children(id)
        .iter()
        .any(|&c| matches!(tree.kind(c), Kind::AlertTag(_)));
    vec![
        Run::glyph(indent, Style::default(), Glyph::Blank),
        Run::text(marker, color),
        if title {
            Run::glyph(
                text,
                color.add_modifier(Modifier::BOLD),
                Glyph::AlertTag(alert),
            )
        } else {
            Run::text(text, color.add_modifier(Modifier::ITALIC))
        },
    ]
}

/// A `>` line of a plain quote: marker yellow, the text yellow italic.
fn citation_runs(tree: &Tree, id: NodeId) -> Vec<Run> {
    let (indent, marker) = indent_and_marker(tree, id);
    let quote = Style::default().fg(Color::Yellow);
    let text = marker.end..local(tree, id).end;
    let mut runs = Vec::new();
    if !indent.is_empty() {
        runs.push(Run::glyph(indent, Style::default(), Glyph::Blank));
    }
    runs.push(Run::text(marker, quote));
    runs.push(Run::text(text, quote.add_modifier(Modifier::ITALIC)));
    runs
}

fn heading_runs(tree: &Tree, id: NodeId, accent: Color) -> Vec<Run> {
    let (_, marker) = indent_and_marker(tree, id);
    let title = Style::default().fg(accent).add_modifier(Modifier::BOLD);
    vec![
        Run::text(marker.clone(), MARKER),
        Run::text(marker.end..local(tree, id).end, title),
    ]
}

fn list_item_runs(tree: &Tree, id: NodeId, accent: Color) -> Vec<Run> {
    let (indent, marker) = indent_and_marker(tree, id);
    let mut runs = vec![
        Run::glyph(indent, Style::default(), Glyph::Blank),
        Run::text(marker, Style::default().fg(accent)),
    ];
    runs.extend(line_text_runs(tree, id));
    runs
}

/// A definition's marker (`[^label]:`, indent included) then its text.
fn footnote_start_runs(tree: &Tree, id: NodeId) -> Vec<Run> {
    let (_, marker) = indent_and_marker(tree, id);
    let mut runs = vec![Run::text(0..marker.end, footnote_style())];
    runs.extend(line_text_runs(tree, id));
    runs
}

/// The inline runs of a line's `Text` (a blank line: its whitespace).
fn line_text_runs(tree: &Tree, id: NodeId) -> Vec<Run> {
    match child(tree, id, &Kind::Text) {
        Some(text) => text_runs(tree, text),
        None => {
            let line = local(tree, id);
            if line.is_empty() {
                Vec::new()
            } else {
                vec![Run::text(line, Style::default())]
            }
        }
    }
}
