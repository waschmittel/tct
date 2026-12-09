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
        let mut row = 0;
        while row < tree.row_count() {
            let table = tree.enclosing(row, |k| matches!(k, crate::syntax::Kind::Table { .. }));
            if let Some(table) = table {
                lines.extend(render_table(&tree, table, self.accent));
                row = tree.rows_of(table).end;
                continue;
            }
            let styled = styled_line(&tree, row, self.accent);
            lines.extend(layout(tree.row_str(row), &styled, self.width));
            row += 1;
        }
        Rendered { lines }
    }
}

/// The read view's visual lines for one classified source line.
fn layout(line: &str, styled: &StyledLine, width: DisplayCol) -> Vec<Line<'static>> {
    let mut spans = spans(line, &styled.runs);
    match styled.layout {
        Layout::Verbatim => vec![Line::from(spans)],
        Layout::Code => {
            if let Some(first) = spans.first_mut() {
                first.content = format!("  {}", first.content).into();
            }
            vec![Line::from(spans)]
        }
        Layout::Wrap { indent } => wrap_spans_with_indent(spans, width, indent),
    }
}

/// One span per run, with the read view's glyph substitutions.
fn spans(line: &str, runs: &[Run]) -> Vec<Span<'static>> {
    runs.iter()
        .map(|run| {
            let text = &line[run.range.clone()];
            let content = match run.glyph {
                Glyph::Text => text.to_string(),
                Glyph::Blank => " ".repeat(DisplayCol::of(text).get()),
                Glyph::Pipe => "│".to_string(),
                Glyph::Rule { matrix } => rule_text(text, matrix),
                Glyph::AlertTag(alert) => alert.header(DisplayCol::of(text.trim_end())),
            };
            Span::styled(content, run.style)
        })
        .collect()
}

impl Rendered {
    pub fn lines(&self) -> &[Line<'static>] {
        &self.lines
    }
}
