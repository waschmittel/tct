//! The editor's help page is written by hand (ADR-0011), so nothing ties
//! it to the keys: this sweep presses every key a terminal can send in the
//! usual contexts and fails when the editor does something the plain
//! textarea would not, while its help page does not name the key.

use std::collections::BTreeSet;

use super::*;
use crate::app::LoadedBoard;
use crate::insert::text_area_input::TextAreaInput;
use crate::model::board::BoardMeta;
use crate::ui::{DESCRIPTION_EDITOR_LEFT, DESCRIPTION_EDITOR_RIGHT};

/// Named by the help hint itself (`F1 / Ctrl+H:help`), and its aliases.
const HELP_KEYS: &[&str] = &["f1", "shift+f1", "ctrl+h", "ctrl+?", "ctrl+/"];
/// Terminals send `Ctrl+I` as Tab (ADR-0012); where Super is reported it is
/// `Cmd+I`, italic like `Ctrl+E`.
const ALIASES: &[&str] = &["ctrl+i"];
/// Keys the sweep must not press — they read the real clipboard — but
/// which the editor handles: they must be named all the same.
const CLIPBOARD: &[&str] = &[
    "ctrl+c",
    "ctrl+x",
    "ctrl+v",
    "ctrl+ins",
    "shift+ins",
    "shift+del",
];

/// The key names the help page lists: `ctrl+c / x / v` names three,
/// `shift+←↑↓→` four, `ctrl+t, r` (a chord) its first key.
fn documented() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, rows) in DESCRIPTION_EDITOR_LEFT
        .iter()
        .chain(DESCRIPTION_EDITOR_RIGHT)
    {
        for (keys, _) in rows.iter() {
            let keys = keys.split(" (").next().unwrap();
            let mut prefix = String::new();
            for part in keys.split(" / ") {
                let part = part.split(", ").next().unwrap().trim();
                let full = match part.rfind('+') {
                    Some(at) => {
                        prefix = part[..=at].to_string();
                        part.to_string()
                    }
                    None => format!("{prefix}{part}"),
                };
                let (mods, key) = full.split_at(full.rfind('+').map_or(0, |at| at + 1));
                if key.chars().count() > 1 && key.chars().all(|c| "←↑↓→".contains(c)) {
                    out.extend(key.chars().map(|c| format!("{mods}{c}")));
                } else {
                    out.insert(full);
                }
            }
        }
    }
    out
}

fn name(key: &KeyEvent) -> String {
    let m = key.modifiers;
    let mut out = String::new();
    if m.contains(KeyModifiers::CONTROL) {
        out.push_str("ctrl+");
    }
    if m.contains(KeyModifiers::ALT) {
        out.push_str("alt+");
    }
    let char_key = matches!(key.code, KeyCode::Char(_) | KeyCode::BackTab);
    if m.contains(KeyModifiers::SHIFT) && !char_key {
        out.push_str("shift+");
    }
    out.push_str(&match key.code {
        KeyCode::Char(c) => c.to_string(),
        KeyCode::F(n) => format!("f{n}"),
        KeyCode::PageUp => "pgup".into(),
        KeyCode::PageDown => "pgdn".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::BackTab => "shift+tab".into(),
        KeyCode::Insert => "ins".into(),
        KeyCode::Delete => "del".into(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::Backspace => "backspace".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        other => format!("{other:?}").to_lowercase(),
    });
    out
}

fn sweep() -> Vec<KeyEvent> {
    let (none, shift, ctrl, alt) = (
        KeyModifiers::NONE,
        KeyModifiers::SHIFT,
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
    );
    let mut keys = Vec::new();
    for c in ('a'..='z').chain(['?', '/']) {
        keys.push(KeyEvent::new(KeyCode::Char(c), ctrl));
        keys.push(KeyEvent::new(KeyCode::Char(c), alt));
    }
    for n in 1..=12 {
        keys.push(KeyEvent::new(KeyCode::F(n), none));
        keys.push(KeyEvent::new(KeyCode::F(n), shift));
    }
    for code in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::PageUp,
        KeyCode::PageDown,
        KeyCode::Home,
        KeyCode::End,
    ] {
        for m in [none, shift, ctrl, alt, alt | shift] {
            keys.push(KeyEvent::new(code, m));
        }
    }
    for code in [
        KeyCode::Tab,
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Backspace,
        KeyCode::Delete,
    ] {
        keys.push(KeyEvent::new(code, none));
    }
    keys.push(KeyEvent::new(KeyCode::BackTab, shift));
    keys.push(KeyEvent::new(KeyCode::Insert, ctrl));
    keys.retain(|k| !["ctrl+v"].contains(&name(k).as_str()));
    keys
}

/// Text, cursor: a paragraph, lists, a quote, headings, a footnote. (Not a
/// table: every edit there reflows it, so plain textarea keys would differ.)
const CONTEXTS: &[(&str, (usize, usize))] = &[
    ("Some plain text here.\nSecond line.", (0, 5)),
    ("- item one\n- item two", (0, 10)),
    ("1. first\n2. second", (1, 3)),
    ("> quoted text\n> more", (0, 4)),
    ("intro\n# One\na\n## Two\nb", (2, 1)),
    ("text[^1]\n\n[^1]: note", (2, 7)),
];

#[test]
fn every_key_the_editor_handles_is_on_its_help_page() {
    let documented = documented();
    let board = LoadedBoard::new(BoardMeta::new("b".into()), vec![], Default::default());
    let mut missing = BTreeSet::new();
    for key in sweep() {
        for &(text, (row, col)) in CONTEXTS {
            let mut editor = make_editor(text);
            editor.set_focus(true);
            cursor_at(&mut editor, row, col);
            let mut plain = TextAreaInput::from_initial(text);
            plain.textarea.jump(Pos::new(row, CharCol::new(col)));

            let outcome = editor.handle_key(key, Some(&board));
            plain.textarea.input(key);
            let same = matches!(outcome, InsertOutcome::Stay)
                && editor.input.textarea.lines() == plain.textarea.lines()
                && editor.input.textarea.pos() == plain.textarea.pos()
                && editor.input.textarea.selection() == plain.textarea.selection();
            let key_name = name(&key);
            if !same
                && !documented.contains(&key_name)
                && !HELP_KEYS.contains(&key_name.as_str())
                && !ALIASES.contains(&key_name.as_str())
            {
                missing.insert(format!("{key_name} (in {text:?})"));
            }
        }
    }
    for key in CLIPBOARD {
        if !documented.contains(*key) {
            missing.insert((*key).to_string());
        }
    }
    assert!(
        missing.is_empty(),
        "handled but not on the description editor's help page: {missing:#?}"
    );
}

#[test]
fn the_help_key_names_expand_as_meant() {
    let d = documented();
    for key in [
        "ctrl+x",
        "ctrl+v",
        "alt+x",
        "alt+shift+↓",
        "shift+←",
        "alt+↑",
        "ctrl+t",
        "f2",
        "ctrl+o",
        "enter",
        "↑",
        "shift+pgdn",
        "ctrl+pgdn",
        "shift+tab",
        "esc",
        "ctrl+q",
        "shift+ins",
    ] {
        assert!(
            d.contains(key),
            "{key} not expanded from the help rows: {d:?}"
        );
    }
}
