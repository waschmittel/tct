//! The read view breaks lines where the editor does (ADR-0015): both views of
//! the same description are rendered through the real card-detail popup and
//! compared row by row. The editor's rows are mapped back to the source
//! exactly (every text cell carries a marker highlight), so each row is known
//! as (source row, start byte); the read view's row must show the same cells
//! in the same columns. The only exceptions are the documented ones: tables
//! are re-aligned and never wrapped, code lines are indented by two and never
//! wrapped (ADR-0028) — the harness asserts those explicitly.

use super::*;
use crate::syntax::{Kind, Tree};
use crate::text_units::{Cursor, DisplayCol, Pos, next_cluster};
use crate::ui::markdown::{Glyph, classify};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

/// Marks the editor's text cells; no syntax style uses it.
const MARK: Modifier = Modifier::RAPID_BLINK;

/// Terminal widths: text widths from a few columns up to `WRAP_WIDTH`.
const TERMINAL_WIDTHS: &[u16] = &[12, 17, 23, 31, 44, 60, 77, 100, 130];

/// One visual row of the editor: its text cells as (column, symbol, byte).
struct EditorRow {
    line: usize,
    cells: Vec<(u16, String, usize)>,
}

/// Both views of one description at one terminal width.
struct Views {
    /// The text width both views wrap at.
    width: u16,
    /// The editor's buffer lines (tabs expanded).
    lines: Vec<String>,
    editor: Vec<EditorRow>,
    /// The read view's description rows, as drawn (`None`: covered by the
    /// wide char before).
    read: Vec<Vec<Option<String>>>,
}

/// The card's popup, as `card_detail` places it for `text`.
fn popup(term_w: u16, term_h: u16, text: &str) -> Rect {
    crate::ui::card_detail::popup_rect(Rect::new(0, 0, term_w, term_h), text)
}

/// Renders `text` in both views; `None` when the terminal was too short to
/// show it whole (the caller retries taller).
fn try_views(app: &mut App, text: &str, term_w: u16, term_h: u16) -> Option<Views> {
    set_description(app, text);
    app.board_mut().unwrap().detail_scroll = 0;

    // Read view: the description starts one row below the popup's top
    // border, `PAD` (2) columns off its left one (`card_detail.rs`).
    let buffer = render_to_buffer_sized(app, term_w, term_h);
    let area = popup(term_w, term_h, text);
    let inner = Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 2);
    let width = inner.width - 4;
    let read: Vec<Vec<Option<String>>> = (inner.y + 1..inner.bottom())
        .map(|y| {
            shown_cells(&buffer, y, inner.x + 2..inner.x + 2 + width)
                .into_iter()
                .map(|c| c.map(|c| c.symbol().to_string()))
                .collect()
        })
        .collect();

    // Editor: `LEFT_PAD` (1) column off the border, one column wider than
    // the text for the caret. Every byte of every line is highlighted with
    // `MARK`, so a marked cell is source text and an unmarked one padding.
    let card_id = app.board().unwrap().current_card_id().cloned().unwrap();
    let mut editor =
        crate::insert::markdown_editor::MarkdownEditor::new(card_id, text, app.accent_color());
    let ta = &mut editor.input.textarea;
    ta.set_cursor_render_mode(tui_textarea::CursorRenderMode::Hidden);
    ta.jump(Pos::line_start(0));
    let lines: Vec<String> = ta.lines().to_vec();
    for (row, line) in lines.iter().enumerate() {
        ta.highlight(row, 0..line.len(), Style::new().add_modifier(MARK), 1);
    }
    app.start_insert(Box::new(editor));
    let buffer = render_to_buffer_sized(app, term_w, term_h);
    app.cancel_insert();
    assert_eq!(
        popup(term_w, term_h, &lines.join("\n")),
        area,
        "the popup keeps its size while editing"
    );

    let mut editor = Vec::new();
    let (mut line, mut at) = (0, 0);
    let mut started = false;
    let skip_invisible = |line: &str, at: &mut usize| {
        while *at < line.len() {
            let next = next_cluster(line, *at);
            if DisplayCol::of(&line[*at..next]) != DisplayCol::ZERO {
                break;
            }
            *at = next;
        }
    };
    for y in inner.y..inner.bottom() {
        if line >= lines.len() {
            break;
        }
        // Next source line once this one is shown whole.
        skip_invisible(&lines[line], &mut at);
        if started && at == lines[line].len() {
            line += 1;
            at = 0;
            if line >= lines.len() {
                break;
            }
        }
        let mut row = EditorRow {
            line,
            cells: Vec::new(),
        };
        for (col, cell) in shown_cells(&buffer, y, inner.x + 1..inner.x + 1 + width + 1)
            .into_iter()
            .enumerate()
        {
            let Some(cell) = cell.filter(|c| c.modifier.contains(MARK)) else {
                continue;
            };
            let src = &lines[line];
            skip_invisible(src, &mut at);
            let next = next_cluster(src, at);
            assert_eq!(
                cell.symbol(),
                &src[at..next],
                "editor cell {col} of row {y} is not the source at byte {at} of {src:?}"
            );
            row.cells.push((col as u16, cell.symbol().to_string(), at));
            at = next;
        }
        started = true;
        editor.push(row);
    }
    if let Some(last) = lines.get(line) {
        skip_invisible(last, &mut at);
    }
    // The read view has one row less (it starts a row lower).
    let shown_whole = line + 1 >= lines.len()
        && lines.get(line).is_none_or(|l| at == l.len())
        && editor.len() < usize::from(inner.height);
    shown_whole.then_some(Views {
        width,
        lines,
        editor,
        read,
    })
}

fn views(app: &mut App, text: &str, term_w: u16) -> Views {
    let mut term_h = 40;
    loop {
        if let Some(views) = try_views(app, text, term_w, term_h) {
            return views;
        }
        term_h = term_h
            .checked_mul(2)
            .expect("description too long to render");
    }
}

/// A row as text, for messages.
fn shown(row: &[Option<String>]) -> String {
    row.iter().flatten().map(String::as_str).collect()
}

/// Where both views of `text` at `term_w` differ: the first differing row,
/// any code line drawn otherwise, a read-view row the editor lacks.
fn differences(app: &mut App, text: &str, term_w: u16) -> Vec<String> {
    let v = views(app, text, term_w);
    let lines: Vec<&str> = v.lines.iter().map(String::as_str).collect();
    let styled = classify(&lines, ratatui::style::Color::Cyan);
    let tree = Tree::from_lines(&lines);
    let mut out = Vec::new();
    let mut read = v.read.iter();
    let blank: Vec<Option<String>> = vec![Some(" ".into()); v.width as usize];
    let mut row = 0;
    while row < v.editor.len() {
        let line = v.editor[row].line;
        let src = lines[line];
        let rows: Vec<&EditorRow> = v.editor[row..]
            .iter()
            .take_while(|r| r.line == line)
            .collect();
        row += rows.len();
        let starts: Vec<usize> = rows
            .iter()
            .map(|r| r.cells.first().map_or(0, |c| c.2))
            .collect();
        let table = tree.enclosing(line, |k| matches!(k, Kind::Table { .. }));
        if table.is_some() || matches!(tree.kind(tree.row(line)), Kind::CodeLine) {
            // Documented exception: one row however wide, the editor wraps.
            let got = read.next().unwrap_or(&blank);
            if table.is_none() {
                // Control chars take no cell.
                let want: String = format!("  {src}").replace(|c: char| c.is_control(), "");
                let want = &want[..DisplayCol::from(v.width).fitting_prefix(&want)];
                if shown(got).trim_end() != want.trim_end() {
                    out.push(format!(
                        "code line {line} {src:?}: read view {:?}",
                        shown(got)
                    ));
                }
            }
            continue;
        }
        let glyphs: Vec<std::ops::Range<usize>> = styled[line]
            .runs
            .iter()
            .filter(|r| r.glyph != Glyph::Text)
            .map(|r| r.range.clone())
            .collect();
        for (i, erow) in rows.iter().enumerate() {
            let got = read.next().unwrap_or(&blank);
            let mismatch = (0..v.width).find(|&col| {
                let read = got[col as usize].as_deref();
                let cell = erow
                    .cells
                    .iter()
                    .find(|c| c.0 <= col && col < c.0 + DisplayCol::of(&c.1).to_u16().max(1));
                match cell {
                    // A substitute: any glyphs, as wide (the columns after
                    // it are compared).
                    Some((_, _, byte)) if glyphs.iter().any(|g| g.contains(byte)) => false,
                    // The space that ends a row may reach into the editor's
                    // caret column; the read view clips it.
                    Some((start, sym, _))
                        if start + DisplayCol::of(sym).to_u16() > v.width
                            && sym.chars().all(char::is_whitespace) =>
                    {
                        !matches!(read, Some(" ") | None)
                    }
                    Some((start, sym, _)) if *start == col => read != Some(sym.as_str()),
                    // The cell a wide char covers.
                    Some(_) => read.is_some(),
                    None => read != Some(" "),
                }
            });
            // Beyond the read view: only the space ending a row.
            let overhang = erow.cells.iter().any(|c| {
                c.0 + DisplayCol::of(&c.1).to_u16() > v.width
                    && !c.1.chars().all(char::is_whitespace)
            });
            let mismatch = mismatch.or(overhang.then_some(v.width));
            if let Some(col) = mismatch {
                let edit: String = erow.cells.iter().map(|c| c.1.as_str()).collect();
                out.push(format!(
                    "line {line} {src:?} (width {}), row {i} (starts {starts:?}), column {col}:\n  editor {edit:?}\n  read   {:?}",
                    v.width,
                    shown(got)
                ));
                return out;
            }
        }
    }
    if let Some(extra) = read.find(|r| shown(r).trim() != "") {
        out.push(format!(
            "read view row past the editor's: {:?}",
            shown(extra)
        ));
    }
    out
}

fn app() -> App {
    let id = seed_demo_board();
    let mut app = App::new(Some(id)).unwrap();
    // The description alone: no checklist or labels take its rows.
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    let card = board.cards.get_mut(&card_id).unwrap();
    card.checklist.clear();
    card.label_ids.clear();
    let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    crate::input::handle_input(&mut app, enter).unwrap();
    assert_eq!(app.mode, AppMode::CardDetail);
    app
}

fn assert_same_breaks(docs: &[String], widths: &[u16]) {
    with_temp_dir(|| {
        let mut app = app();
        let mut failures = Vec::new();
        for doc in docs.iter().filter(|d| !d.is_empty()) {
            for &w in widths {
                for d in differences(&mut app, doc, w) {
                    failures.push(format!("{doc:?} at terminal width {w}: {d}"));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} differences, first ones:\n{}",
            failures.len(),
            failures
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    });
}

/// Prose whose rows end at, one before and one after the edge, for every
/// text width: word lengths 1 to 13, one, two and three spaces between.
fn prose() -> Vec<String> {
    let mut docs = Vec::new();
    for len in 1..=13 {
        for gap in [" ", "  ", "   "] {
            let words: Vec<String> = (0..60)
                .map(|i| "abcdefghijklmnopqrstuvwxyz"[..(len + i % 3).min(26)].to_string())
                .collect();
            docs.push(words.join(gap));
        }
    }
    // Every line length around every text width, a word after it.
    for n in 1..=84 {
        let head = "x".repeat(n);
        docs.push(format!("{head} y"));
        docs.push(format!("{head}  y"));
        docs.push(format!("{head} "));
        docs.push(head.clone());
        docs.push(format!("a {head} b"));
        docs.push(format!("a {head}{}", "z".repeat(90)));
    }
    docs
}

/// Hanging indents, markup, clusters and spaces at the edge.
fn markdown() -> Vec<String> {
    let words = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do \
        eiusmod tempor incididunt ut labore et dolore magna aliqua";
    let long = format!("{words} {words}");
    let mut docs = vec![
        format!("- {long}"),
        format!("* {long}"),
        format!("  - {long}"),
        format!("      - {long}"),
        format!("{}- {long}", " ".repeat(40)),
        format!("1. {long}"),
        format!("10. {long}"),
        format!("   12. {long}"),
        format!("> {long}"),
        format!(">> {long}"),
        format!("> > {long}"),
        format!("> - {long}"),
        format!("> [!note]\n> {long}"),
        format!("> [!warning] {long}"),
        format!(">>> [!tip]\n{long}\n- {long}\n>>>"),
        format!(">>>\n{long}\n>>>"),
        format!("[^1]: {long}\n    {long}"),
        format!("[^note]: {long}"),
        format!("# {long}"),
        format!("###### {long}"),
        format!("Some **bold {long}** and *italic* {long}"),
        format!("`code {long}` and ~~struck {long}~~"),
        format!("***both*** {long}[^1] {long}"),
        format!("```\n{long}\n```\n{long}"),
        format!("```rust {long}\nx\n```"),
        format!("| a | b |\n|---|---|\n| {long} | {long} |\n\n{long}"),
        format!("|  | x |\n|---|---|\n| r | {long} |"),
        format!("{long}-{long}"),
        "well-known non-trivial up-to-date state-of-the-art word-word-word-word-word-word-word"
            .repeat(3),
        "a\u{a0}b c\u{a0}d ".repeat(30),
        "x\u{202f}y z\u{2007}9 ".repeat(30),
        "日本語の文章です。".repeat(20),
        "日本語 文章 です ".repeat(20),
        "a\u{3000}b\u{3000}".repeat(40),
        "a😀 b👨\u{200d}👩\u{200d}👧 c🇩🇪 d❤\u{fe0f} e\u{301} ".repeat(15),
        "word, (word) \"word\" word. word; word: word! word?".repeat(5),
        format!("trailing spaces {long}    "),
        format!("    leading spaces {long}"),
        format!("{long}\n\n\n{long}"),
        format!("a\tb\tc {long}\n\t- tabbed {long}"),
        format!("line\r\n{long}\r"),
        crate::test_support::MARKDOWN_VARIANTS.to_string(),
    ];
    docs.push(include_str!("../../../docs/user-guide.md").to_string());
    docs.push(include_str!("../../../README.md").to_string());
    docs
}

#[test]
fn the_read_view_breaks_prose_where_the_editor_does() {
    assert_same_breaks(&prose(), TERMINAL_WIDTHS);
}

#[test]
fn the_read_view_breaks_markdown_where_the_editor_does() {
    assert_same_breaks(&markdown(), TERMINAL_WIDTHS);
}

#[test]
fn the_read_view_breaks_the_random_corpus_where_the_editor_does() {
    // The guide and README are covered above; the random documents are short,
    // so narrow terminals are where they wrap.
    // A CRLF ends a line for the read view but leaves a `\r` in the
    // editor's line (typing and pasting never put one there).
    let docs: Vec<String> = crate::test_support::markdown_corpus()
        .split_off(2)
        .into_iter()
        .filter(|d| !d.contains("\r\n"))
        .collect();
    assert_same_breaks(&docs, &[12, 17, 31]);
}
