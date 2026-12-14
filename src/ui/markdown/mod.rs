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
    /// The text laid out for each source line: the line itself, a table's
    /// rows re-aligned.
    texts: Vec<String>,
    /// Each visual line's origin: the byte of its source line's text it
    /// starts at, and the column that byte is drawn at.
    origins: Vec<(usize, DisplayCol)>,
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
        let mut out = Rendered {
            lines: Vec::new(),
            starts: Vec::with_capacity(tree.row_count()),
            texts: Vec::with_capacity(tree.row_count()),
            origins: Vec::new(),
        };
        let mut row = 0;
        while row < tree.row_count() {
            let table = tree.enclosing(row, |k| matches!(k, crate::syntax::Kind::Table { .. }));
            if let Some(table) = table {
                // One visual line per table line.
                for (line, text) in render_table(&tree, table, self.accent) {
                    out.starts.push(out.lines.len());
                    out.lines.push(line);
                    out.texts.push(text);
                    out.origins.push((0, DisplayCol::ZERO));
                }
                row = tree.rows_of(table).end;
                continue;
            }
            out.starts.push(out.lines.len());
            let line = tree.row_str(row);
            let styled = styled_line(&tree, row, self.accent);
            let laid_out = layout(line, &styled, self.width);
            out.origins.extend(origins(line, &styled, self.width));
            debug_assert_eq!(out.origins.len(), out.lines.len() + laid_out.len());
            out.lines.extend(laid_out);
            out.texts.push(line.to_string());
            row += 1;
        }
        out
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

/// Where [`layout`]'s visual lines start: the byte and the column it is
/// drawn at — behind a code line's indent, a wrapped row's hanging indent.
fn origins(line: &str, styled: &StyledLine, width: DisplayCol) -> Vec<(usize, DisplayCol)> {
    match styled.layout {
        Layout::Verbatim => vec![(0, DisplayCol::ZERO)],
        Layout::Code => vec![(0, CODE_INDENT)],
        Layout::Wrap => crate::insert::text_area_input::soft_wrap(line, width)
            .into_iter()
            .map(|(bytes, indent)| (bytes.start, indent))
            .collect(),
    }
}

/// The read view indents code lines by this much.
const CODE_INDENT: DisplayCol = DisplayCol::new(2);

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

    /// The text laid out for each source line: the line itself (tabs
    /// expanded), a table's rows re-aligned — what the view draws, but for
    /// same-width glyph substitutions (ADR-0015).
    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    /// Where bytes `bytes` of source line `row`'s text are drawn: a visual
    /// line and its columns for each visual line they cross; for an empty
    /// range, the place it sits at.
    pub fn cells(&self, row: usize, bytes: Range<usize>) -> Vec<(usize, Range<DisplayCol>)> {
        let (Some(&first), Some(text)) = (self.starts.get(row), self.texts.get(row)) else {
            return Vec::new();
        };
        let end = self
            .starts
            .get(row + 1)
            .copied()
            .unwrap_or(self.lines.len());
        let bytes = bytes.start.min(text.len())..bytes.end.min(text.len());
        let mut out = Vec::new();
        for line in first..end {
            let (from, col) = self.origins[line];
            let to = self
                .origins
                .get(line + 1)
                .filter(|_| line + 1 < end)
                .map_or(text.len(), |o| o.0);
            let last = line + 1 == end;
            let (start, stop) = (bytes.start.max(from), bytes.end.min(to));
            let hit = if bytes.is_empty() {
                (from..to).contains(&bytes.start) || (last && bytes.start == to)
            } else {
                start < stop
            };
            if hit {
                let at = |b: usize| col + DisplayCol::of(&text[from..b]);
                let start = start.min(stop);
                out.push((line, at(start)..at(stop.max(start))));
                if bytes.is_empty() {
                    break;
                }
            }
        }
        out
    }
}
