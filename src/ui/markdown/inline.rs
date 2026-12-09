use ratatui::style::{Color, Modifier, Style};

use super::classify::{Run, local};
use crate::inline_markup::Mark;
use crate::syntax::{Kind, NodeId, Tree};

pub(super) const MARKER: Style = Style::new().fg(Color::DarkGray);

/// Footnote references and definition labels; the text itself stays as typed.
pub(super) fn footnote_style() -> Style {
    Style::default().fg(Color::Magenta)
}

/// The runs of an inline text node (`Text`, `Cell`): references magenta,
/// span delimiters gray, span content in its mark's style (a reference in it
/// too), unmarked text plain.
pub(super) fn text_runs(tree: &Tree, text: NodeId) -> Vec<Run> {
    let mut runs = Vec::new();
    for &child in tree.children(text) {
        let range = local(tree, child);
        match tree.kind(child) {
            Kind::FootnoteRef { .. } => runs.push(Run::text(range, footnote_style())),
            Kind::Span(mark) => {
                let parts = tree.children(child);
                let open = local(tree, parts[0]);
                let close = local(tree, parts[parts.len() - 1]);
                runs.push(Run::text(open.clone(), MARKER));
                runs.push(Run::text(open.end..close.start, mark_style(*mark)));
                runs.push(Run::text(close, MARKER));
            }
            _ => runs.push(Run::text(range, Style::default())),
        }
    }
    runs
}

/// The content style of a span (rules: `crate::inline_markup`).
fn mark_style(mark: Mark) -> Style {
    let plain = Style::default();
    match mark {
        Mark::BoldItalic => plain.add_modifier(Modifier::BOLD | Modifier::ITALIC),
        Mark::Bold => plain.add_modifier(Modifier::BOLD),
        Mark::Strike => plain.add_modifier(Modifier::CROSSED_OUT),
        Mark::Italic => plain.add_modifier(Modifier::ITALIC),
        Mark::Code => plain.fg(Color::Green).bg(Color::Rgb(40, 40, 40)),
    }
}
