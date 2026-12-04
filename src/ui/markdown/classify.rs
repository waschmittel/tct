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
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "editor highlighting will consume it")
)]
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
        let line_text = source_lines[idx];
        let len = line_text.len();
        idx += 1;
        // Code fence / code block lines: no inline highlighting, no wrapping.
        if line_text.starts_with("```") {
            in_code_block = !in_code_block;
            let runs = vec![Run::text(0..len, Style::default().fg(Color::DarkGray))];
            out.push(line(line_text, runs, Layout::Verbatim));
            continue;
        }
        if in_code_block {
            let runs = vec![Run::text(0..len, Style::default().fg(Color::Green))];
            out.push(line(line_text, runs, Layout::Code));
            continue;
        }

        if is_quote_fence(line_text) && (!in_quote || closes_quote(line_text)) {
            let opening = !in_quote;
            if opening {
                alert = fence_alert(line_text);
            }
            let color = Style::default().fg(alert.map_or(Color::Yellow, Alert::tui_color));
            let runs = match alert.filter(|_| opening) {
                Some(a) => {
                    let tag = line_text.trim_start()[3..].trim_start();
                    let lead = len - tag.len();
                    vec![
                        Run::text(0..lead, color),
                        Run::glyph(
                            lead..len,
                            color.add_modifier(Modifier::BOLD),
                            Glyph::AlertTag(a),
                        ),
                    ]
                }
                None => vec![Run::text(0..len, color)],
            };
            out.push(line(line_text, runs, Layout::Verbatim));
            in_quote = opening;
            if !opening {
                alert = None;
            }
            prev_cite = false;
            continue;
        }
        if in_quote {
            let color = alert.map_or(Color::Yellow, Alert::tui_color);
            let style = Style::default().fg(color).add_modifier(Modifier::ITALIC);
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
            if let Some(a) = alert {
                let color = Style::default().fg(a.tui_color());
                let indent = len - trimmed.len();
                let rest = indent + marker_len..len;
                let runs = vec![
                    Run::glyph(0..indent, Style::default(), Glyph::Blank),
                    Run::text(indent..indent + marker_len, color),
                    if first {
                        Run::glyph(rest, color.add_modifier(Modifier::BOLD), Glyph::AlertTag(a))
                    } else {
                        Run::text(rest, color.add_modifier(Modifier::ITALIC))
                    },
                ];
                let layout = Layout::Wrap {
                    indent: indent + marker_len,
                };
                out.push(line(line_text, runs, layout));
                continue;
            }
        } else {
            prev_cite = false;
            alert = None;
        }

        if is_table_line(line_text)
            && let Some(len) = table_block_len(&source_lines[idx - 1..])
        {
            out.push(Block::Table(idx - 1..idx - 1 + len));
            idx += len - 1;
            continue;
        }

        let layout = Layout::Wrap {
            indent: detect_list_indent(line_text),
        };
        out.push(line(line_text, line_runs(line_text, accent), layout));
    }
    out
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
