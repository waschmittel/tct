use std::ops::Range;

use ratatui::style::Color;
use ratatui::text::{Line, Span};

use crate::text_units::DisplayCol;

mod classify;
mod inline;
mod table;
#[cfg(test)]
mod tests;
mod wrap;

pub(crate) use classify::classify;
use classify::*;
#[cfg(test)]
pub(crate) use classify::{Glyph, Layout, StyledLine};
pub use table::widest_table_line;
use table::*;
#[cfg(test)]
use wrap::wrap_spans;
pub(super) use wrap::wrap_spans_with_indent;

/// The read view wraps here; the editor caps its text width to it.
pub const WRAP_WIDTH: DisplayCol = DisplayCol::new(80);

/// Renders markdown text into the read view's styled, word-wrapped visual
/// lines (the editor highlights its buffer with [`classify`] instead). List
/// indentation is detected per source line; callers don't pass it in.
pub struct MarkdownRenderer<'a> {
    text: &'a str,
    width: DisplayCol,
    accent: Color,
}

/// Result of rendering markdown: the styled, word-wrapped visual lines.
pub struct Rendered {
    lines: Vec<Line<'static>>,
    /// The visual line each source line starts at.
    starts: Vec<usize>,
}

impl<'a> MarkdownRenderer<'a> {
    /// Build a renderer over raw markdown text. Source lines are split with
    /// `str::lines()`, so a trailing '\n' adds no empty line.
    pub fn new(text: &'a str, width: DisplayCol, accent: Color) -> Self {
        Self {
            text,
            width,
            accent,
        }
    }

    pub fn render(&self) -> Rendered {
        // Tabs as the editor shows them; ratatui would drop them.
        let text = crate::tabs::expand(self.text);
        let tree = crate::syntax::Tree::parse(&text);
        let mut lines: Vec<Line<'static>> = Vec::new();
        let mut starts = Vec::with_capacity(tree.row_count());
        let mut row = 0;
        while row < tree.row_count() {
            let table = tree.enclosing(row, |k| matches!(k, crate::syntax::Kind::Table { .. }));
            if let Some(table) = table {
                // One visual line per table line.
                let first = lines.len();
                lines.extend(render_table(&tree, table, self.accent));
                let rows = tree.rows_of(table);
                starts.extend((0..rows.len()).map(|i| first + i));
                row = rows.end;
                continue;
            }
            starts.push(lines.len());
            let styled = styled_line(&tree, row, self.accent);
            lines.extend(layout(tree.row_str(row), &styled, self.width));
            row += 1;
        }
        Rendered { lines, starts }
    }
}

/// The read view's visual lines for one classified source line.
fn layout(line: &str, styled: &StyledLine, width: DisplayCol) -> Vec<Line<'static>> {
    let whole = || spans(line, &styled.runs, 0..line.len());
    match styled.layout {
        Layout::Verbatim => vec![Line::from(whole())],
        Layout::Code => {
            let mut spans = whole();
            if let Some(first) = spans.first_mut() {
                first.content = format!("  {}", first.content).into();
            }
            vec![Line::from(spans)]
        }
        // The editor's rows, so the preview breaks where the user typed
        // (ADR-0015). A row may end in the space the editor puts into its
        // caret column; the view clips it.
        Layout::Wrap => crate::insert::text_area_input::soft_wrap(line, width)
            .into_iter()
            .map(|(bytes, indent)| {
                let mut row = spans(line, &styled.runs, bytes);
                if indent > DisplayCol::ZERO {
                    row.insert(0, Span::raw(" ".repeat(indent.get())));
                }
                Line::from(row)
            })
            .collect(),
    }
}

/// One span per run within `bytes`, with the read view's glyph substitutions;
/// a substitute is cut at the columns its source is cut at.
fn spans(line: &str, runs: &[Run], bytes: Range<usize>) -> Vec<Span<'static>> {
    runs.iter()
        .filter_map(|run| {
            let start = run.range.start.max(bytes.start);
            let end = run.range.end.min(bytes.end);
            // Empty runs stay (a code line's indent takes the first one's style).
            if start > end || (start == end && !run.range.is_empty()) {
                return None;
            }
            let content = match run.glyph {
                Glyph::Text => line[start..end].to_string(),
                other => {
                    let whole = substitute(&line[run.range.clone()], other);
                    let at =
                        |byte| DisplayCol::of(&line[run.range.start..byte]).fitting_prefix(&whole);
                    whole[at(start)..at(end)].to_string()
                }
            };
            Some(Span::styled(content, run.style))
        })
        .collect()
}

/// What the read view draws for `text`: as wide, other glyphs.
fn substitute(text: &str, glyph: Glyph) -> String {
    match glyph {
        Glyph::Text => text.to_string(),
        Glyph::Blank => " ".repeat(DisplayCol::of(text).get()),
        Glyph::Pipe => "│".to_string(),
        Glyph::Rule { matrix } => rule_text(text, matrix),
        Glyph::AlertTag(alert) => alert.header(DisplayCol::of(text.trim_end())),
    }
}

/// The editor's screen rows: its buffer with the editor's highlighting (the
/// source text, no glyph substitution), wrapped as the textarea wraps it at
/// text width `width` — for what lies outside the textarea's viewport (the
/// focus editor's dimmed fringe rows, ADR-0039).
pub(crate) struct EditorRows {
    pub lines: Vec<Line<'static>>,
    /// The screen row each buffer line starts at.
    pub starts: Vec<usize>,
    /// The byte each screen row starts at, in its buffer line.
    row_bytes: Vec<usize>,
}

impl EditorRows {
    pub fn new(buffer: &[String], width: DisplayCol, accent: Color) -> Self {
        let lines: Vec<&str> = buffer.iter().map(String::as_str).collect();
        let styled = classify(&lines, accent);
        let mut out = Self {
            lines: Vec::new(),
            starts: Vec::with_capacity(lines.len()),
            row_bytes: Vec::new(),
        };
        for (line, styled) in lines.iter().zip(&styled) {
            out.starts.push(out.lines.len());
            for (bytes, indent) in crate::insert::text_area_input::soft_wrap(line, width) {
                out.row_bytes.push(bytes.start);
                let mut row: Vec<Span<'static>> = styled
                    .runs
                    .iter()
                    .filter_map(|run| {
                        let start = run.range.start.max(bytes.start);
                        let end = run.range.end.min(bytes.end);
                        (start < end).then(|| Span::styled(line[start..end].to_string(), run.style))
                    })
                    .collect();
                if indent > DisplayCol::ZERO {
                    row.insert(0, Span::raw(" ".repeat(indent.get())));
                }
                out.lines.push(Line::from(row));
            }
        }
        out
    }

    /// The screen row of byte `byte` in buffer line `row`.
    pub fn screen_row(&self, row: usize, byte: usize) -> usize {
        let Some(&start) = self.starts.get(row) else {
            return self.lines.len().saturating_sub(1);
        };
        let end = self
            .starts
            .get(row + 1)
            .copied()
            .unwrap_or(self.lines.len());
        let within = self.row_bytes[start..end].partition_point(|&b| b <= byte);
        start + within.saturating_sub(1)
    }
}

impl Rendered {
    pub fn lines(&self) -> &[Line<'static>] {
        &self.lines
    }

    /// The visual line each source line starts at.
    pub fn row_starts(&self) -> &[usize] {
        &self.starts
    }
}
