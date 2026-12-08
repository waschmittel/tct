use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

use super::*;
use crate::insert::table::{Table, delimiter_aligns, is_table_line};

/// Number of lines of the pipe table starting at the first line (header,
/// delimiter row, body rows), or `None` when no table starts there.
pub(crate) fn table_block_len(lines: &[&str]) -> Option<usize> {
    lines.get(1).filter(|l| delimiter_aligns(l).is_some())?;
    Some(lines.iter().take_while(|l| is_table_line(l)).count())
}

/// Display width of the widest pipe-table line, so the detail popup can grow to fit it.
pub fn widest_table_line<'a>(lines: impl IntoIterator<Item = &'a str>) -> usize {
    lines
        .into_iter()
        .filter(|l| is_table_line(l))
        .map(|l| crate::tabs::expand(l).width())
        .max()
        .unwrap_or(0)
}

/// A pipe table re-aligned to its cells (box pipes are glyph substitutions),
/// never wrapped, and no extra rows — the delimiter row becomes the rule
/// under the header.
pub(super) fn render_table(block: &[&str], accent: Color) -> Vec<Line<'static>> {
    let owned: Vec<String> = block.iter().map(|l| l.to_string()).collect();
    let Some(table) = Table::parse(&owned) else {
        return layout_all(block, &classify_table(block, accent));
    };
    let rendered = table.render().lines;
    let rendered: Vec<&str> = rendered.iter().map(String::as_str).collect();
    layout_all(&rendered, &table_rows(&rendered, table.is_matrix(), accent))
}

fn layout_all(lines: &[&str], styled: &[StyledLine]) -> Vec<Line<'static>> {
    lines
        .iter()
        .zip(styled)
        .flat_map(|(line, styled)| layout(line, styled, 0))
        .collect()
}

/// Runs of a table's lines: line 1 is the rule under the header.
pub(super) fn table_rows(lines: &[&str], matrix: bool, accent: Color) -> Vec<StyledLine> {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| StyledLine {
            runs: match i {
                1 => vec![Run::glyph(
                    0..line.len(),
                    border_style(),
                    Glyph::Rule { matrix },
                )],
                _ => row_runs(line, i == 0, matrix, accent),
            },
            layout: Layout::Verbatim,
        })
        .collect()
}

pub(super) fn border_style() -> Style {
    Style::default().fg(Color::DarkGray)
}

/// One table row. In a matrix (empty top-left cell) the first column is bold
/// like the header, and the outer borders are blank (spaces).
fn row_runs(line: &str, header: bool, matrix: bool, accent: Color) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut pipes = 0; // unescaped pipes seen so far; the first cell sits after pipe 1
    let total = unescaped_pipes(line);
    for run in line_runs(line, accent) {
        let style = |pipes: usize| {
            if header || (matrix && pipes == 1) {
                run.style.add_modifier(Modifier::BOLD)
            } else {
                run.style
            }
        };
        let mut text = run.range.start;
        let mut escaped = false;
        for (i, c) in line[run.range.clone()].char_indices() {
            let i = run.range.start + i;
            if c == '|' && !escaped {
                if text < i {
                    runs.push(Run::glyph(text..i, style(pipes), run.glyph));
                }
                pipes += 1;
                // A matrix's outer pipes are blank in the read view; the editor
                // still shows them, so they keep the border color.
                let outer = matrix && (pipes == 1 || pipes == total);
                let glyph = if outer { Glyph::Blank } else { Glyph::Pipe };
                runs.push(Run::glyph(i..i + 1, border_style(), glyph));
                text = i + 1;
            }
            escaped = c == '\\' && !escaped;
        }
        if text < run.range.end {
            runs.push(Run::glyph(text..run.range.end, style(pipes), run.glyph));
        }
    }
    runs
}

fn unescaped_pipes(line: &str) -> usize {
    let mut escaped = false;
    let mut n = 0;
    for c in line.chars() {
        n += (c == '|' && !escaped) as usize;
        escaped = c == '\\' && !escaped;
    }
    n
}

/// The rule under the header. A matrix has no outer borders, so its rule has
/// no corners either.
pub(super) fn rule_text(line: &str, matrix: bool) -> String {
    let first = line.find('|');
    let last = line.rfind('|');
    line.char_indices()
        .map(|(i, c)| match c {
            '|' if matrix && (Some(i) == first || Some(i) == last) => '─',
            '|' if Some(i) == first => '├',
            '|' if Some(i) == last => '┤',
            '|' => '┼',
            ' ' if first.is_none_or(|f| i < f) => ' ',
            _ => '─',
        })
        .collect()
}
