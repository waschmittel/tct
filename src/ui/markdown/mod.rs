use ratatui::style::Color;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

mod classify;
mod inline;
mod quote;
mod table;
#[cfg(test)]
mod tests;
mod wrap;

pub(crate) use classify::classify;
use classify::*;
use inline::*;
pub(crate) use quote::*;
pub use table::widest_table_line;
pub(crate) use table::*;
#[cfg(test)]
use wrap::wrap_spans;
pub(super) use wrap::wrap_spans_with_indent;

pub const WRAP_WIDTH: usize = 80;

/// Renders markdown text into styled, word-wrapped visual lines.
///
/// `MarkdownRenderer` is the single public entry point for turning raw
/// markdown source into ratatui `Line<'static>` values. List indentation
/// is detected automatically per source line; callers don't pass it in.
pub struct MarkdownRenderer<'a> {
    text: &'a str,
    width: usize,
    accent: Color,
}

/// Result of rendering markdown: the styled, word-wrapped visual lines.
pub struct Rendered {
    pub lines: Vec<Line<'static>>,
}

impl<'a> MarkdownRenderer<'a> {
    /// Build a renderer over raw markdown text. Source lines are split with
    /// `str::lines()`, which drops a trailing empty entry for a trailing '\n'
    /// — matching the existing description-text behavior.
    pub fn new(text: &'a str, width: usize, accent: Color) -> Self {
        Self {
            text,
            width,
            accent,
        }
    }

    pub fn render(&self) -> Rendered {
        // Tabs as the editor shows them (`crate::tabs`); ratatui would drop them.
        let text = crate::tabs::expand(self.text);
        let refs: Vec<&str> = text.lines().collect();
        render_source_lines(&refs, self.width, self.accent)
    }
}

fn render_source_lines(source_lines: &[&str], width: usize, accent: Color) -> Rendered {
    let mut lines: Vec<Line<'static>> = Vec::new();
    for block in blocks(source_lines, accent) {
        match block {
            Block::Line(text, styled) => lines.extend(layout(text, &styled, width)),
            Block::Table(range) => lines.extend(render_table(&source_lines[range], accent)),
        }
    }
    Rendered { lines }
}

/// The read view's visual lines for one classified source line.
fn layout(line: &str, styled: &StyledLine, width: usize) -> Vec<Line<'static>> {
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
                Glyph::Blank => " ".repeat(text.len()),
                Glyph::Pipe => "│".to_string(),
                Glyph::Rule { matrix } => rule_text(text, matrix),
                Glyph::AlertTag(alert) => alert.header(text.trim_end().width()),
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
