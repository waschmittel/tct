//! Tabs never reach the buffer (`crate::tabs`): typed, opened, pasted or
//! replaced, a tab takes the spaces up to the same tab stop.

use super::*;
use crate::command::Command;
use crate::tabs::expand;

const PREFIXES: [&str; 9] = ["", "a", "ab", "abc", "abcd", "abcde", "日", "日本x", "ä"];

#[test]
fn a_typed_tab_inserts_the_spaces_an_expanded_tab_takes() {
    for prefix in PREFIXES {
        let want = [expand(&format!("{prefix}\t"))];
        let mut e = make_editor(prefix);
        press(&mut e, KeyCode::Tab);
        assert_eq!(editor_lines(&e), want, "{prefix:?}");
        // Paste mode inserts the raw key: the same spaces.
        let mut e = make_editor(prefix);
        paste_mode_on(&mut e);
        press(&mut e, KeyCode::Tab);
        assert_eq!(editor_lines(&e), want, "{prefix:?} in paste mode");
    }
}

#[test]
fn opened_tabs_are_expanded_without_modifying_the_text() {
    let mut e = make_editor("a\tb\n\tc\n日\td");
    assert_eq!(editor_lines(&e), ["a   b", "    c", "日  d"]);
    assert!(!e.input.is_modified(), "opening alone must not save");
    let out = e.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()), None);
    assert!(
        matches!(out, InsertOutcome::Cancel),
        "no unsaved-changes prompt"
    );
}

#[test]
fn saving_after_an_edit_stores_spaces() {
    let mut e = make_editor("a\tb");
    press(&mut e, KeyCode::Char('!'));
    match ctrl_out(&mut e, 's') {
        InsertOutcome::Save(Command::EditCardDescription { body, .. }) => {
            assert_eq!(body, "a   b!");
        }
        _ => panic!("expected InsertOutcome::Save"),
    }
}

#[test]
fn pasted_tabs_expand_from_the_column_they_land_at() {
    let mut e = make_editor("ab");
    e.handle_paste("\tx\n\ty");
    assert_eq!(editor_lines(&e), ["ab  x", "    y"]);

    // Over a selection: from where the selection starts.
    let mut e = make_editor("abcdef");
    select(&mut e, (0, 1), (0, 4));
    e.handle_paste("\t|");
    assert_eq!(editor_lines(&e), ["a   |ef"]);

    let mut e = make_editor("日");
    paste_mode_on(&mut e);
    e.handle_paste("\tz");
    assert_eq!(editor_lines(&e), ["日  z"]);
}

/// Open Find & Replace for `query` with a pasted `replacement`, focus on the
/// Replace field.
fn replace_with(e: &mut MarkdownEditor, query: &str, replacement: &str) {
    cursor_at(e, 0, 0);
    ctrl(e, 'r');
    for c in query.chars() {
        plain(e, c);
    }
    press(e, KeyCode::Tab);
    e.handle_paste(replacement);
}

#[test]
fn a_replacement_tab_expands_where_it_lands() {
    let mut e = make_editor("ab X");
    replace_with(&mut e, "X", "\t!");
    press(&mut e, KeyCode::Enter);
    assert_eq!(editor_lines(&e), [expand("ab \t!")]);
}

#[test]
fn replace_all_expands_each_tab_at_its_final_column() {
    // Applied right to left, but each tab lands after the replacements left
    // of it: the result equals expanding the replaced text in one go.
    let mut e = make_editor("aX bbX c\nX");
    replace_with(&mut e, "X", "\t");
    e.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT), None);
    assert_eq!(editor_lines(&e), [expand("a\t bb\t c"), expand("\t")]);
    assert!(editor_lines(&e).iter().all(|l| !l.contains('\t')));
}

#[test]
fn the_tab_width_is_the_textareas() {
    let e = make_editor("");
    assert_eq!(
        e.input.textarea.tab_length() as usize,
        crate::tabs::TAB_WIDTH
    );
}
