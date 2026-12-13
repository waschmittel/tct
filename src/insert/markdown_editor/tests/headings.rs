//! `PgUp`/`PgDn` heading jumps, `Shift` selection and the `Ctrl+O`
//! navigator (ADR-0039).

use super::*;
use crate::outline::{NO_HEADINGS, PEEK_TTL};

const DOC: &str = "intro\n# One\na\n## Two\nb\n```\n# not one\n```\n# Three\nc";

fn key(e: &mut MarkdownEditor, code: KeyCode, modifiers: KeyModifiers) -> InsertOutcome {
    e.handle_key(KeyEvent::new(code, modifiers), None)
}

/// The full-screen editor (the outline is its own), at the text's start.
fn at_start(text: &str) -> MarkdownEditor {
    let mut e = make_editor(text);
    e.set_focus(true);
    cursor_at(&mut e, 0, 0);
    e
}

#[test]
fn pgdn_lands_on_each_headings_text_then_the_end() {
    let mut e = at_start(DOC);
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e), (1, 2));
    assert!(e.take_scroll_to_cursor(), "the heading goes to the top");
    assert!(!e.take_scroll_to_cursor(), "asking clears it");
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e), (3, 3));
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e), (8, 2), "the fenced line is code");
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e), (9, 1), "past the last: the end");
    assert_eq!(editor_lines(&e), DOC.lines().collect::<Vec<_>>(), "no edit");
    assert!(!e.input.is_modified());
}

#[test]
fn pgup_goes_to_the_section_start_then_heading_by_heading() {
    let mut e = make_editor(DOC);
    cursor_at(&mut e, 4, 1);
    press(&mut e, KeyCode::PageUp);
    assert_eq!(editor_cursor(&e), (3, 3), "section start");
    press(&mut e, KeyCode::PageUp);
    assert_eq!(editor_cursor(&e), (1, 2));
    press(&mut e, KeyCode::PageUp);
    assert_eq!(editor_cursor(&e), (0, 0), "before the first: the start");
}

#[test]
fn shift_selects_to_the_heading() {
    let mut e = at_start(DOC);
    key(&mut e, KeyCode::PageDown, KeyModifiers::SHIFT);
    key(&mut e, KeyCode::PageDown, KeyModifiers::SHIFT);
    let (from, to) = e.input.textarea.selection().expect("a selection");
    assert_eq!((from.row, to.row), (0, 3));
    press(&mut e, KeyCode::PageUp);
    assert!(
        e.input.textarea.selection().is_none(),
        "a plain jump drops it"
    );
}

#[test]
fn without_headings_pgdn_scrolls_and_ctrl_o_says_so() {
    let text: String = (0..60).map(|i| format!("line {i}\n")).collect();
    let mut e = at_start(&text);
    let buf_area = ratatui::layout::Rect::new(0, 0, 40, 10);
    let mut buf = ratatui::buffer::Buffer::empty(buf_area);
    ratatui::widgets::Widget::render(&e.input.textarea, buf_area, &mut buf);
    press(&mut e, KeyCode::PageDown);
    assert!(
        editor_cursor(&e).0 >= 10,
        "a page down: {:?}",
        editor_cursor(&e)
    );
    assert!(!e.toc().visible());
    assert!(matches!(
        ctrl_out(&mut e, 'o'),
        InsertOutcome::StayWithStatus(Some(m)) if m == NO_HEADINGS
    ));
    assert!(!e.toc().navigating());
}

#[test]
fn a_jump_shows_the_contents_until_the_next_key_or_time() {
    let mut e = at_start(DOC);
    press(&mut e, KeyCode::PageDown);
    assert!(e.toc().visible() && !e.toc().navigating());
    plain(&mut e, 'x');
    assert!(!e.toc().visible());
    press(&mut e, KeyCode::PageDown);
    e.tick(std::time::Instant::now() + PEEK_TTL);
    assert!(!e.toc().visible());
}

#[test]
fn the_navigator_jumps_with_arrows_and_closes_without_leaving_the_editor() {
    let mut e = at_start(DOC);
    assert!(matches!(ctrl_out(&mut e, 'o'), InsertOutcome::Stay));
    assert!(e.toc().navigating());
    press(&mut e, KeyCode::Down);
    press(&mut e, KeyCode::Down);
    assert_eq!(editor_cursor(&e), (3, 3));
    press(&mut e, KeyCode::Up);
    assert_eq!(editor_cursor(&e), (1, 2));
    // Letters type text: they close the navigator and are typed.
    plain(&mut e, 'j');
    assert!(!e.toc().visible());
    assert_eq!(editor_lines(&e)[1], "# jOne");
    // Esc closes the navigator, not the editor (nothing to discard asked).
    ctrl(&mut e, 'o');
    assert!(matches!(
        key(&mut e, KeyCode::Esc, KeyModifiers::NONE),
        InsertOutcome::Stay
    ));
    assert!(!e.toc().visible());
    ctrl(&mut e, 'o');
    assert!(matches!(ctrl_out(&mut e, 'o'), InsertOutcome::Stay));
    assert!(!e.toc().visible(), "Ctrl+O closes it again");
}

#[test]
fn heading_keys_wait_for_an_armed_chord_and_the_find_bar() {
    let mut e = make_editor("| a |\n|---|\n| b |\n# H");
    cursor_at(&mut e, 0, 2);
    ctrl(&mut e, 't');
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e).0, 0, "the chord took the key");

    let mut e = at_start(DOC);
    ctrl(&mut e, 'f');
    press(&mut e, KeyCode::PageDown);
    assert_eq!(editor_cursor(&e), (0, 0), "the find bar took the key");
}

#[test]
fn open_at_starts_on_a_row_shown_at_the_top() {
    let mut e = make_editor(DOC);
    e.open_at(3);
    assert_eq!(editor_cursor(&e), (3, 0));
    assert!(e.take_scroll_to_cursor());
    e.open_at(99);
    assert_eq!(editor_cursor(&e).0, 9, "clamped");
}

#[test]
fn a_paste_or_a_modified_arrow_closes_the_navigator_and_acts() {
    let mut e = at_start(DOC);
    ctrl(&mut e, 'o');
    e.handle_paste("pasted ");
    assert!(!e.toc().visible());
    assert_eq!(editor_lines(&e)[0], "pasted intro");
    press(&mut e, KeyCode::Down);
    assert_eq!(editor_cursor(&e).0, 1, "a plain cursor move again");

    let mut e = make_editor("| a |\n|---|\n| b |\n| c |\n# H");
    e.set_focus(true);
    cursor_at(&mut e, 3, 2);
    ctrl(&mut e, 'o');
    key(&mut e, KeyCode::Up, KeyModifiers::ALT);
    assert!(!e.toc().visible());
    assert!(
        editor_lines(&e)[2].contains(" c "),
        "Alt+↑ swapped the rows"
    );
}

#[test]
fn f2_and_ctrl_o_t_pin_the_outline_full_screen_only() {
    use crate::command::Command;
    let board = |pinned| {
        let mut meta = crate::model::board::BoardMeta::new("b".into());
        meta.toc_pinned = pinned;
        crate::app::LoadedBoard::new(meta, vec![], Default::default())
    };
    let pin = |e: &mut MarkdownEditor, code, pinned| {
        e.handle_key(
            KeyEvent::new(code, KeyModifiers::NONE),
            Some(&board(pinned)),
        )
    };
    let mut e = at_start(DOC);
    e.set_focus(true);
    assert!(matches!(
        pin(&mut e, KeyCode::F(2), false),
        InsertOutcome::Apply(Command::SetTocPinned { pinned: true })
    ));
    ctrl(&mut e, 'o');
    assert!(matches!(
        pin(&mut e, KeyCode::Char('t'), true),
        InsertOutcome::Apply(Command::SetTocPinned { pinned: false })
    ));
    assert!(e.toc().navigating());
    assert!(!e.input.is_modified());

    // The popup has no outline: F2 and Ctrl+O do nothing, `t` is typed.
    let mut e = make_editor(DOC);
    cursor_at(&mut e, 0, 0);
    assert!(matches!(
        pin(&mut e, KeyCode::F(2), false),
        InsertOutcome::Stay
    ));
    ctrl(&mut e, 'o');
    assert!(!e.toc().navigating());
    assert!(matches!(
        pin(&mut e, KeyCode::Char('t'), false),
        InsertOutcome::Stay
    ));
    assert_eq!(editor_lines(&e)[0], "tintro");
}
