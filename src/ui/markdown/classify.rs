//! Markdown classification: every source line becomes styled byte ranges over
//! its unchanged text. The read view lays these out (wrapping, same-width
//! glyph substitution, ADR-0015); an editor can apply them to its buffer as is.

use std::ops::Range;

use ratatui::style::{Color, Modifier, Style};

use super::*;
use crate::alert::Alert;
use crate::insert::table::{Table, is_table_line};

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

/// A source line, or a pipe table spanning the given source lines (the read
/// view re-aligns tables, so it classifies their re-rendered lines itself).
pub(super) enum Block<'a> {
    Line(&'a str, StyledLine),
    Table(Range<usize>),
}

/// Classify every source line (split with `str::lines()`); one entry per line.
pub(crate) fn classify(lines: &[&str], accent: Color) -> Vec<StyledLine> {
    let mut out = Vec::with_capacity(lines.len());
    for block in blocks(lines, accent) {
        match block {
            Block::Line(_, line) => out.push(line),
            Block::Table(range) => out.extend(classify_table(&lines[range], accent)),
        }
    }
    out
}

/// The block structure: code fences, multiline quotes and alerts, citations,
/// tables, and plain lines with inline markup.
pub(super) fn blocks<'a>(source_lines: &[&'a str], accent: Color) -> Vec<Block<'a>> {
    let mut out = Vec::new();
    let mut in_code_block = false;
    let mut in_quote = false;
    let mut alert: Option<Alert> = None;
    let mut prev_cite = false;
    let line = |text: &'a str, runs, layout| Block::Line(text, StyledLine { runs, layout });

    let mut idx = 0;
    while idx < source_lines.len() {
        let start = idx;
        let line_text = source_lines[start];
        let len = line_text.len();
        idx += 1;
        // Code fence / code block lines: no inline highlighting, no wrapping.
        if crate::code_fence::is_fence(line_text) {
            in_code_block = !in_code_block;
            // Code ends a `>` quote: a `>` line after it starts a new one.
            prev_cite = false;
            out.push(line(
                line_text,
                vec![Run::text(0..len, FENCE)],
                Layout::Verbatim,
            ));
            continue;
        }
        if in_code_block {
            out.push(line(line_text, vec![Run::text(0..len, CODE)], Layout::Code));
            continue;
        }

        if is_quote_fence(line_text) && (!in_quote || closes_quote(line_text)) {
            let opening = !in_quote;
            if opening {
                alert = fence_alert(line_text);
            }
            let runs = quote_fence_runs(line_text, alert, opening);
            out.push(line(line_text, runs, Layout::Verbatim));
            in_quote = opening;
            if !opening {
                alert = None;
            }
            prev_cite = false;
            continue;
        }
        if in_quote {
            let style = Style::default()
                .fg(quote_color(alert))
                .add_modifier(Modifier::ITALIC);
            let runs = vec![Run::text(0..len, style)];
            out.push(line(line_text, runs, Layout::Wrap { indent: 0 }));
            continue;
        }

        let trimmed = line_text.trim_start();
        if let Some(marker_len) = citation_marker_len(trimmed) {
            let first = !prev_cite;
            if first {
                alert = quote_alert(line_text);
            }
            prev_cite = true;
            if let Some(alert) = alert {
                let indent = len - trimmed.len();
                let text_start = indent + marker_len;
                let runs = alert_citation_runs(line_text, indent, text_start, alert, first);
                let hanging = lead_width(line_text) + marker_len;
                out.push(line(line_text, runs, Layout::Wrap { indent: hanging }));
                continue;
            }
        } else {
            prev_cite = false;
            alert = None;
        }

        if is_table_line(line_text)
            && let Some(rows) = table_block_len(&source_lines[start..])
        {
            out.push(Block::Table(start..start + rows));
            idx = start + rows;
            continue;
        }

        let layout = Layout::Wrap {
            indent: detect_list_indent(line_text),
        };
        out.push(line(line_text, line_runs(line_text, accent), layout));
    }
    out
}

const FENCE: Style = Style::new().fg(Color::DarkGray);
const CODE: Style = Style::new().fg(Color::Green);

/// Quotes are yellow; alerts take their kind's color.
fn quote_color(alert: Option<Alert>) -> Color {
    alert.map_or(Color::Yellow, Alert::tui_color)
}

/// A `>>>` line in the quote's color; an opening `>>> [!kind]` has its tag
/// drawn as the kind.
fn quote_fence_runs(line: &str, alert: Option<Alert>, opening: bool) -> Vec<Run> {
    let len = line.len();
    let color = Style::default().fg(quote_color(alert));
    match alert.filter(|_| opening) {
        Some(alert) => {
            let tag = line.trim_start()[">>>".len()..].trim_start();
            let lead = len - tag.len();
            vec![
                Run::text(0..lead, color),
                Run::glyph(
                    lead..len,
                    color.add_modifier(Modifier::BOLD),
                    Glyph::AlertTag(alert),
                ),
            ]
        }
        None => vec![Run::text(0..len, color)],
    }
}

/// A `>` line of an alert: the indent blank, then the marker (up to
/// `text_start`) and the text in the alert's color — on the first line the
/// tag, drawn as the kind.
fn alert_citation_runs(
    line: &str,
    indent: usize,
    text_start: usize,
    alert: Alert,
    first: bool,
) -> Vec<Run> {
    let color = Style::default().fg(alert.tui_color());
    let text = text_start..line.len();
    vec![
        Run::glyph(0..indent, Style::default(), Glyph::Blank),
        Run::text(indent..text_start, color),
        if first {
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

/// A pipe table's source lines: header, rule, body rows; plain lines when it
/// does not parse.
pub(crate) fn classify_table(block: &[&str], accent: Color) -> Vec<StyledLine> {
    let owned: Vec<String> = block.iter().map(|l| l.to_string()).collect();
    match Table::parse(&owned) {
        Some(table) => table_rows(block, table.is_matrix(), accent),
        None => block
            .iter()
            .map(|l| StyledLine {
                runs: line_runs(l, accent),
                layout: Layout::Verbatim,
            })
            .collect(),
    }
}
