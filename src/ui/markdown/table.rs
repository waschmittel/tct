use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

use super::classify::{Glyph, Run, local, styled_line};
use super::inline::text_runs;
use super::layout;
use crate::insert::table::Table;
use crate::syntax::{Kind, NodeId, Tree};
use crate::text_units::DisplayCol;

/// Display width of the widest pipe-table line, so the detail popup can grow to fit it.
pub fn widest_table_line(description: &str) -> DisplayCol {
    let text = crate::tabs::expand(description);
    let tree = Tree::parse(&text);
    (0..tree.row_count())
        .filter(|&r| {
            matches!(
                tree.kind(tree.row(r)),
                Kind::TableRow { .. } | Kind::DelimiterRow
            )
        })
        .map(|r| DisplayCol::of(tree.row_str(r)))
        .max()
        .unwrap_or_default()
}

/// A pipe table re-aligned to its cells (box pipes are glyph substitutions),
/// never wrapped, and no extra rows — the delimiter row becomes the rule
/// under the header. Each row with the text it was laid out from.
pub(super) fn render_table(
    tree: &Tree,
    table: NodeId,
    accent: Color,
) -> Vec<(Line<'static>, String)> {
    let source: Vec<String> = tree
        .rows_of(table)
        .map(|r| tree.row_str(r).to_string())
        .collect();
    let table = Table::parse(&source).expect("the tree found a delimiter row");
    let rendered = table.render().lines.join("\n");
    let tree = Tree::parse(&rendered);
    (0..tree.row_count())
        .map(|row| {
            let text = tree.row_str(row);
            let [line] = layout(text, &styled_line(&tree, row, accent), DisplayCol::ZERO)
                .try_into()
                .expect("a table row is one visual line");
            (line, text.to_string())
        })
        .collect()
}

pub(super) fn border_style() -> Style {
    Style::default().fg(Color::DarkGray)
}

/// The runs of a table line: the delimiter row is the rule under the
/// header; in a row, header cells and a matrix's first column (labels on
/// the left) are bold, and a matrix's outer borders are blank (spaces).
pub(super) fn table_row_runs(tree: &Tree, row: NodeId) -> Vec<Run> {
    let table = tree.parent(row).expect("a row has a table");
    let matrix = matches!(tree.kind(table), Kind::Table { matrix: true });
    let header = match tree.kind(row) {
        Kind::TableRow { header } => *header,
        _ => {
            let glyph = Glyph::Rule { matrix };
            return vec![Run::glyph(local(tree, row), border_style(), glyph)];
        }
    };
    let total = tree
        .children(row)
        .iter()
        .filter(|&&c| tree.kind(c) == &Kind::Pipe)
        .count();
    let mut pipes = 0; // pipes passed; the first cell sits after pipe 1
    let mut runs = Vec::new();
    for &part in tree.children(row) {
        let bold = header || (matrix && pipes == 1);
        let style = |s: Style| {
            if bold {
                s.add_modifier(Modifier::BOLD)
            } else {
                s
            }
        };
        match tree.kind(part) {
            Kind::Pipe => {
                pipes += 1;
                // A matrix's outer pipes are blank in the read view; the editor
                // still shows them, so they keep the border color.
                let outer = matrix && (pipes == 1 || pipes == total);
                let glyph = if outer { Glyph::Blank } else { Glyph::Pipe };
                runs.push(Run::glyph(local(tree, part), border_style(), glyph));
            }
            Kind::Cell => runs.extend(text_runs(tree, part).into_iter().map(|mut run| {
                run.style = style(run.style);
                run
            })),
            _ => runs.push(Run::text(local(tree, part), style(Style::default()))),
        }
    }
    runs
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
            // The indent stays, so the rule lines up with the rows.
            c if c.is_whitespace() && first.is_none_or(|f| i < f) => c,
            _ => '─',
        })
        .collect()
}
