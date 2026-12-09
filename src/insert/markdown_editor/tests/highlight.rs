use super::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

const WIDTH: u16 = 100; // wider than every fixture line: no wrapping

fn render(e: &MarkdownEditor) -> Buffer {
    assert!(e.highlights_are_current(), "stale highlights");
    let height = e.input.textarea.lines().len() as u16;
    let area = Rect::new(0, 0, WIDTH, height);
    let mut buf = Buffer::empty(area);
    (&e.input.textarea).render(area, &mut buf);
    buf
}

/// Cell style at (col, row) of an unwrapped ASCII line.
fn at(buf: &Buffer, col: usize, row: usize) -> Style {
    let cell = &buf[(col as u16, row as u16)];
    Style::default()
        .fg(cell.fg)
        .bg(cell.bg)
        .add_modifier(cell.modifier)
}

/// The editor's base text style patched with `style`, as a cell shows it.
fn shown(style: Style) -> Style {
    let s = Style::default().fg(Color::White).patch(style);
    Style::default()
        .fg(s.fg.unwrap_or(Color::Reset))
        .bg(s.bg.unwrap_or(Color::Reset))
        .add_modifier(s.add_modifier)
}

const DOC: &str = "\
# Title
Some **bold**, *italic*, `code` and a ref[^1].
- item
> quote
```
let x = 1;
```
| a | b |
|---|---|
| c | d |
[^1]: Note.
plain";

#[test]
fn variants_fixture_is_what_the_editor_saves() {
    // The highlighting goldens show the editor as users see it: on text the
    // editor itself wrote (see `MARKDOWN_VARIANTS`).
    let mut e = make_editor(crate::test_support::MARKDOWN_VARIANTS);
    normalize(&mut e.input.textarea);
    assert_eq!(
        e.input.textarea.lines().join("\n"),
        crate::test_support::MARKDOWN_VARIANTS
    );
}

#[test]
fn every_char_shows_the_read_views_style() {
    for doc in [DOC, crate::test_support::MARKDOWN_VARIANTS] {
        assert_cells_match_classifier(doc);
    }
}

fn assert_cells_match_classifier(doc: &str) {
    let e = make_editor(doc);
    let buf = render(&e);
    let lines: Vec<&str> = doc.lines().collect();
    assert!(
        lines
            .iter()
            .all(|l| l.is_ascii() && l.len() < WIDTH as usize)
    );
    let styled = crate::ui::markdown::classify(&lines, Color::Cyan);
    let (cursor_row, cursor_col) = e.input.textarea.pos().into();
    for (row, (line, styled)) in lines.iter().zip(&styled).enumerate() {
        for run in &styled.runs {
            for col in run.range.clone() {
                if (row, col) == (cursor_row, cursor_col) {
                    continue;
                }
                assert_eq!(
                    at(&buf, col, row),
                    shown(run.style),
                    "{line:?} col {col} ({:?})",
                    &line[col..col + 1]
                );
            }
        }
    }
}

#[test]
fn headings_list_markers_emphasis_and_code_are_highlighted() {
    let accent = Color::Rgb(1, 2, 3);
    let e = MarkdownEditor::new("card1".into(), DOC, accent);
    let buf = render(&e);
    let title = at(&buf, 2, 0);
    assert_eq!(title.fg, Some(accent));
    assert!(title.add_modifier.contains(Modifier::BOLD));
    assert_eq!(at(&buf, 0, 2).fg, Some(accent), "list marker");
    assert!(at(&buf, 7, 1).add_modifier.contains(Modifier::BOLD), "bold");
    assert_eq!(at(&buf, 5, 1).fg, Some(Color::DarkGray), "`**` marker");
    assert!(
        at(&buf, 16, 1).add_modifier.contains(Modifier::ITALIC),
        "italic"
    );
    assert_eq!(at(&buf, 26, 1).fg, Some(Color::Green), "code span");
    assert_eq!(at(&buf, 0, 5).fg, Some(Color::Green), "code block");
    assert_eq!(at(&buf, 0, 7).fg, Some(Color::DarkGray), "table pipe");
    assert_eq!(at(&buf, 0, 11), shown(Style::default()), "plain text");
}

#[test]
fn matrix_outer_pipes_are_gray_like_the_inner_ones() {
    let e = make_editor("|  | x |\n|---|---|\n| row | 1 |\nend");
    let buf = render(&e);
    for (row, cols) in [(0, [0, 3, 7]), (2, [0, 6, 10])] {
        for col in cols {
            assert_eq!(
                at(&buf, col, row).fg,
                Some(Color::DarkGray),
                "({col}, {row})"
            );
        }
    }
}

#[test]
fn typing_rehighlights() {
    let mut e = make_editor("a **b");
    assert!(!at(&render(&e), 4, 0).add_modifier.contains(Modifier::BOLD));
    press(&mut e, KeyCode::Char('*'));
    press(&mut e, KeyCode::Char('*'));
    assert!(at(&render(&e), 4, 0).add_modifier.contains(Modifier::BOLD));
    press(&mut e, KeyCode::Backspace);
    assert!(!at(&render(&e), 4, 0).add_modifier.contains(Modifier::BOLD));
}

#[test]
fn undo_redo_and_paste_rehighlight() {
    let mut e = make_editor("x");
    e.handle_paste("\n# Head");
    assert_eq!(at(&render(&e), 2, 1).fg, Some(Color::Cyan));
    ctrl(&mut e, 'z');
    assert_eq!(e.input.textarea.lines(), ["x"]);
    render(&e);
    ctrl(&mut e, 'y');
    assert_eq!(at(&render(&e), 2, 1).fg, Some(Color::Cyan));
}

#[test]
fn a_new_block_restyles_the_lines_below() {
    // Opening a fence turns everything below into code; closing it ends that.
    let mut e = make_editor("**b**\n*i*");
    cursor_at(&mut e, 0, 0);
    e.handle_paste("```\n");
    let buf = render(&e);
    assert_eq!(at(&buf, 2, 1).fg, Some(Color::Green));
    assert_eq!(at(&buf, 0, 2).fg, Some(Color::Green));
    ctrl(&mut e, 'z');
    assert!(at(&render(&e), 2, 0).add_modifier.contains(Modifier::BOLD));
}

fn press_shift(e: &mut MarkdownEditor, code: KeyCode) {
    e.handle_key(KeyEvent::new(code, KeyModifiers::SHIFT), None);
}

#[test]
fn selection_and_search_layer_over_the_markdown_style() {
    let mut e = make_editor("aa **bold** zz");
    cursor_at(&mut e, 0, 6);
    press_shift(&mut e, KeyCode::Right);
    press_shift(&mut e, KeyCode::Right);
    let buf = render(&e);
    let selected = at(&buf, 6, 0);
    assert!(
        selected.add_modifier.contains(Modifier::BOLD),
        "{selected:?}"
    );
    assert_ne!(selected.bg, Some(Color::Reset), "selection shows");
    assert!(at(&buf, 7, 0).add_modifier.contains(Modifier::BOLD));

    e.input.textarea.cancel_selection();
    cursor_at(&mut e, 0, 14); // off the match: the cursor cell is opaque
    e.input.textarea.set_search_pattern("ld\\*\\* z").unwrap();
    let buf = render(&e);
    assert_eq!(at(&buf, 8, 0).bg, Some(Color::Blue), "search match");
    assert!(at(&buf, 8, 0).add_modifier.contains(Modifier::BOLD));
    assert_eq!(
        at(&buf, 10, 0).fg,
        Some(Color::White),
        "search fg over marker"
    );
}

#[test]
fn highlights_are_current_detects_unrefreshed_edits() {
    let mut e = make_editor("x");
    assert!(e.highlights_are_current());
    e.input.textarea.insert_str("# y");
    assert!(!e.highlights_are_current());
    e.refresh_highlights();
    assert!(e.highlights_are_current());
}

#[test]
fn highlights_stay_current_across_editing_keys() {
    let mut e = make_editor("| a | b |\n|---|---|\n| c | d |\n\n- one\n1. two\n> q");
    let keys = [
        (KeyCode::Char('x'), KeyModifiers::empty()),
        (KeyCode::Enter, KeyModifiers::empty()),
        (KeyCode::Tab, KeyModifiers::empty()),
        (KeyCode::BackTab, KeyModifiers::SHIFT),
        (KeyCode::Backspace, KeyModifiers::empty()),
        (KeyCode::Delete, KeyModifiers::empty()),
        (KeyCode::Up, KeyModifiers::empty()),
        (KeyCode::Up, KeyModifiers::ALT),
        (KeyCode::Char('b'), KeyModifiers::CONTROL),
        (KeyCode::Char('n'), KeyModifiers::CONTROL),
        (KeyCode::Char('t'), KeyModifiers::CONTROL),
        (KeyCode::Char('z'), KeyModifiers::CONTROL),
        (KeyCode::Char('y'), KeyModifiers::CONTROL),
        (KeyCode::Char('p'), KeyModifiers::CONTROL),
    ];
    // No Ctrl+X/Ctrl+V: they use the system clipboard. Bracketed paste instead.
    let mut seed: usize = 7;
    for _ in 0..500 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let pick = (seed >> 33) % (keys.len() + 1);
        let Some(&(code, mods)) = keys.get(pick) else {
            e.handle_paste("**p** `q`\n```\n");
            assert!(e.highlights_are_current(), "stale after paste");
            continue;
        };
        e.handle_key(KeyEvent::new(code, mods), None);
        assert!(e.highlights_are_current(), "stale after {code:?} {mods:?}");
    }
}
