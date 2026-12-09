//! The read view, the PDF and the editor agree on a description's structure
//! (ADR-0032): which lines are code, which are table rows, where quotes and
//! alerts are, which footnotes exist. Each consumer is asked through its own
//! surface, not through the tree they share, so drift in any of them shows.

use std::collections::BTreeSet;

use ratatui::style::Color;
use tui_textarea::TextArea;

use crate::alert::Alert;
use crate::export::blocks::{Block, parse_doc};
use crate::export::lang::Lang;
use crate::insert::{alert_edit, table_edit};
use crate::text_units::{Cursor, Pos};
use crate::ui::markdown::{Glyph, Layout, StyledLine, classify};

/// Documents where the consumers used to disagree.
const TRICKY: &[&str] = &[
    ">>>\n```\n>>>\n```\nstill quoted\n>>>\nafter",
    "```\n| a | b |\n|---|---|\n```\n| c | d |\n|---|---|",
    ">>> [!tip]\n| a |\n|---|\n> [!note]\n>>>",
    "> [!warning]\n> - item\n> # head\n>\n> body\n\n> [!bogus]\n> x",
    "> a\n```\nx\n```\n> [!note]\n> b",
    "  ```\nnot code\n~~~\n| x |\n| y |\n|---|\n| z |",
    "| **a | b** |\n|---|---|\n| `c | d` |",
    "|  | x |\n|---|---|\n| r | 1 |\n\n| |\n|-|",
    "- a\n   - b\n```\n- c\n```\n1. d",
    ">>>\nunclosed quote\n| a |\n|---|",
    "```\nunclosed code\n> [!note]",
    "text\n>>> [!caution]\n  >>>\nafter\n  > [!tip]\n  > indented alert",
    "a[^1] b[^n]\n\n[^1]: one\n    lazy\n\n    indented\n[^n]: named\n> after",
    ">>>\n[^1]: in a quote\n>>>\nref[^1]",
];

/// What the read view shows a row as.
#[derive(Default)]
struct ReadView {
    /// Code lines, fences excluded.
    code: BTreeSet<usize>,
    /// Code lines and fences.
    fenced: BTreeSet<usize>,
    table: BTreeSet<usize>,
    quote: BTreeSet<usize>,
    alert_titles: usize,
    definitions: BTreeSet<usize>,
}

fn read_view(lines: &[&str]) -> ReadView {
    let quote_colors: Vec<Color> = std::iter::once(Color::Yellow)
        .chain(Alert::ALL.map(Alert::tui_color))
        .collect();
    let mut seen = ReadView::default();
    for (row, (line, styled)) in lines.iter().zip(classify(lines, Color::Cyan)).enumerate() {
        let StyledLine { runs, layout } = &styled;
        if *layout == Layout::Code {
            seen.code.insert(row);
        }
        // A fence: one gray run, never wrapped.
        let fence = *layout == Layout::Verbatim
            && matches!(&runs[..], [r] if r.glyph == Glyph::Text && r.style.fg == Some(Color::DarkGray));
        if *layout == Layout::Code || fence {
            seen.fenced.insert(row);
        }
        // Pipes and rules are drawn as box glyphs; a matrix's outer pipes as blanks.
        let table = runs.iter().any(|r| match r.glyph {
            Glyph::Pipe | Glyph::Rule { .. } => true,
            Glyph::Blank => &line[r.range.clone()] == "|",
            _ => false,
        });
        if table {
            seen.table.insert(row);
        }
        if runs
            .iter()
            .any(|r| r.style.fg.is_some_and(|c| quote_colors.contains(&c)))
        {
            seen.quote.insert(row);
        }
        seen.alert_titles += runs
            .iter()
            .filter(|r| matches!(r.glyph, Glyph::AlertTag(_)))
            .count();
        let marker = runs.first().filter(|r| r.style.fg == Some(Color::Magenta));
        if marker.is_some_and(|r| line[r.range.clone()].trim_end().ends_with("]:")) {
            seen.definitions.insert(row);
        }
    }
    seen
}

/// The editor's answer for every row, with the cursor there.
fn editor_rows(lines: &[&str], ask: impl Fn(&TextArea<'static>) -> bool) -> BTreeSet<usize> {
    let mut ta = TextArea::from(lines.iter().map(|l| l.to_string()));
    (0..lines.len())
        .filter(|&row| {
            ta.jump(Pos::line_start(row));
            ask(&ta)
        })
        .collect()
}

/// `all_cited`: every footnote definition has a reference.
fn assert_agree(doc: &str, all_cited: bool) {
    let lines: Vec<&str> = doc.lines().collect();
    let seen = read_view(&lines);

    // Editor: tables (Tab walks cells), quotes (the alert chord), footnotes.
    assert_eq!(
        editor_rows(&lines, table_edit::in_table),
        seen.table,
        "tables in {doc:?}"
    );
    let quoted = editor_rows(&lines, alert_edit::in_quote);
    // Code inside a `>>>` quote is drawn as code, but is still in the quote.
    let quoted: BTreeSet<usize> = quoted.difference(&seen.fenced).copied().collect();
    let shown: BTreeSet<usize> = seen.quote.difference(&seen.fenced).copied().collect();
    assert_eq!(quoted, shown, "quotes in {doc:?}");
    let owned: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let starts: BTreeSet<usize> = crate::footnote::definitions(&owned)
        .iter()
        .map(|d| d.start)
        .collect();
    // The read view styles no markup inside a `>>>` quote.
    let unquoted: BTreeSet<usize> = starts.difference(&seen.quote).copied().collect();
    assert_eq!(unquoted, seen.definitions, "definitions in {doc:?}");

    // PDF: notes, and code lines, tables and alert boxes outside footnotes
    // (in a definition they are note text).
    if doc.contains("[^") {
        let notes = parse_doc(doc, Lang::En).notes.len();
        assert!(notes <= starts.len(), "notes of {doc:?}");
        if all_cited {
            assert_eq!(notes, starts.len(), "notes of {doc:?}");
        }
        return;
    }
    let pdf = parse_doc(doc, Lang::En).blocks;
    let code: usize = pdf
        .iter()
        .map(|b| match b {
            Block::Code(lines) => lines.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(code, seen.code.len(), "code lines in {doc:?}");
    let table_lines: usize = pdf
        .iter()
        .map(|b| match b {
            Block::Table(t) => t.rows.len() + 1,
            _ => 0,
        })
        .sum();
    assert_eq!(table_lines, seen.table.len(), "table lines in {doc:?}");
    let titles = pdf
        .iter()
        .filter(|b| matches!(b, Block::Text { alert: Some(a), .. } if a.title))
        .count();
    assert_eq!(titles, seen.alert_titles, "alerts in {doc:?}");
}

#[test]
fn read_view_pdf_and_editor_agree_on_tricky_documents() {
    for doc in TRICKY {
        assert_agree(doc, true);
    }
}

#[test]
fn read_view_pdf_and_editor_agree_on_the_corpus() {
    let mut docs = crate::test_support::markdown_corpus();
    docs.push(crate::test_support::MARKDOWN_VARIANTS.to_string());
    // The editor's buffer never holds a tab or a carriage return (ADR-0030).
    for doc in docs.iter().filter(|d| !d.contains(['\t', '\r'])) {
        assert_agree(doc, false);
    }
}
