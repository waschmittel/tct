//! Bracketed paste through `handle_paste` into every text input: each line
//! editor, the export dialog's path and the search query take a paste as one
//! line and keep editing — a pasted line break never confirms.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{handle_input, handle_paste};
use crate::app::{App, AppMode};
use crate::model::card::{Card, ChecklistItem};
use crate::model::label::{Label, LabelColor};
use crate::storage::board_store;
use crate::test_support::{add_list, put_cards, with_temp_dir};

/// Line breaks (with the whitespace around them), tabs and an escape.
const PASTED: &str = "Pasted\r\n\ttitle\t❤\u{fe0f}\u{1b}\n";
/// [`PASTED`] as one line behind a typed `>`: the tab after ">Pasted title"
/// (13 columns) reaches the stop at 16.
const LINE: &str = "Pasted title   ❤\u{fe0f}";

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    handle_input(app, KeyEvent::new(code, modifiers)).unwrap();
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::empty());
}

fn paste(app: &mut App, text: &str) {
    handle_paste(app, text.to_string()).unwrap();
}

/// The board "Test": "To Do" with the card "Card" (checklist item "Item"),
/// the label "bug". Open in the board view.
fn app_on_board() -> App {
    let mut meta = board_store::create_board("Test".into()).unwrap();
    meta.labels = vec![Label::new("bug".into(), LabelColor::Red)];
    board_store::save_board(&meta).unwrap();
    let todo = add_list(&mut meta, "To Do");
    let mut card = Card::new("Card".into());
    card.checklist = vec![ChecklistItem {
        text: "Item".into(),
        completed: false,
    }];
    put_cards(&meta.id, &todo, &mut [card]);
    App::new(Some(meta.id)).unwrap()
}

fn board_names(app: &App) -> Vec<String> {
    app.boards.iter().map(|b| b.name.clone()).collect()
}

fn card_titles(app: &App) -> Vec<String> {
    let board = app.board().unwrap();
    board.cards.values().map(|c| c.title.clone()).collect()
}

fn list_names(app: &App) -> Vec<String> {
    let board = app.board().unwrap();
    board.lists.iter().map(|l| l.name.clone()).collect()
}

fn checklist(app: &App) -> Vec<String> {
    let card = app.board().unwrap().current_card().unwrap();
    card.checklist.iter().map(|i| i.text.clone()).collect()
}

fn label_names(app: &App) -> Vec<String> {
    let board = app.board().unwrap();
    board.meta.labels.iter().map(|l| l.name.clone()).collect()
}

/// A line editor, opened by `open` from a fresh app.
struct Editor {
    name: &'static str,
    open: fn() -> App,
    /// The stored names after the paste landed.
    names: fn(&App) -> Vec<String>,
}

fn board_selector(keys: &str) -> App {
    board_store::create_board("Old".into()).unwrap();
    let mut app = App::new(None).unwrap();
    assert_eq!(app.mode, AppMode::BoardSelector);
    type_keys(&mut app, keys);
    app
}

fn board_view(keys: &str) -> App {
    let mut app = app_on_board();
    type_keys(&mut app, keys);
    app
}

fn card_detail(keys: &str) -> App {
    let mut app = app_on_board();
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.mode, AppMode::CardDetail);
    type_keys(&mut app, keys);
    app
}

fn type_keys(app: &mut App, keys: &str) {
    for c in keys.chars() {
        match c {
            '⏎' => press(app, KeyCode::Enter),
            '↓' => press(app, KeyCode::Down),
            c => press(app, KeyCode::Char(c)),
        }
    }
}

const EDITORS: &[Editor] = &[
    Editor {
        name: "new board",
        open: || board_selector("n"),
        names: board_names,
    },
    Editor {
        name: "rename board",
        open: || board_selector("r"),
        names: board_names,
    },
    Editor {
        name: "new card",
        open: || board_view("n"),
        names: card_titles,
    },
    Editor {
        name: "edit card title (board view)",
        open: || board_view("t"),
        names: card_titles,
    },
    Editor {
        name: "new list",
        open: || board_view("N"),
        names: list_names,
    },
    Editor {
        name: "rename list",
        open: || board_view("r"),
        names: list_names,
    },
    Editor {
        name: "edit card title (card detail)",
        open: || card_detail("t"),
        names: card_titles,
    },
    Editor {
        name: "new checklist item",
        open: || card_detail("a"),
        names: checklist,
    },
    Editor {
        name: "edit checklist item",
        open: || card_detail("↓⏎"),
        names: checklist,
    },
    Editor {
        name: "new label",
        open: || card_detail("Ln"),
        names: label_names,
    },
    Editor {
        name: "rename label",
        open: || card_detail("Le"),
        names: label_names,
    },
];

/// Every line editor takes a paste as one line at the cursor, stays open,
/// and stores it on Enter.
#[test]
fn every_line_editor_takes_a_paste_as_one_line() {
    for editor in EDITORS {
        with_temp_dir(|| {
            let mut app = (editor.open)();
            assert_eq!(app.mode, AppMode::Insert, "{}: editor open", editor.name);
            key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
            press(&mut app, KeyCode::Char('>'));
            paste(&mut app, PASTED);

            assert_eq!(app.mode, AppMode::Insert, "{}: still editing", editor.name);
            let handler = app.insert.as_ref().unwrap();
            let expected = format!(">{LINE}");
            assert_eq!(
                handler.line_buffer(),
                Some(expected.as_str()),
                "{}",
                editor.name
            );
            assert_eq!(
                handler.line_cursor(),
                Some(expected.len()),
                "{}",
                editor.name
            );

            press(&mut app, KeyCode::Enter);
            assert_ne!(app.mode, AppMode::Insert, "{}: confirmed", editor.name);
            let names = (editor.names)(&app);
            assert!(names.contains(&expected), "{}: {names:?}", editor.name);
        });
    }
}

/// A paste lands at the cursor, not at the end.
#[test]
fn a_paste_lands_at_the_cursor() {
    with_temp_dir(|| {
        let mut app = board_view("t");
        press(&mut app, KeyCode::Home);
        paste(&mut app, "My\n");
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Enter);
        assert_eq!(card_titles(&app), ["My Card"]);
    });
}

/// A paste of nothing but line breaks changes nothing and confirms nothing.
#[test]
fn a_paste_of_line_breaks_only_is_ignored() {
    with_temp_dir(|| {
        let mut app = board_view("n");
        paste(&mut app, "\r\n\n");
        assert_eq!(app.mode, AppMode::Insert);
        assert_eq!(app.insert.as_ref().unwrap().line_buffer(), Some(""));
    });
}

/// The export dialog takes a pasted path (copied with its line break) and
/// exports there on Enter.
#[test]
fn the_export_dialog_takes_a_pasted_path() {
    with_temp_dir(|| {
        let start = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let mut app = app_on_board();
        app.export_dir = Some(start.path().to_path_buf());
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(app.mode, AppMode::Dialog);

        key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
        let path = out.path().join("pasted.pdf");
        paste(&mut app, &format!("{}\n", path.display()));
        assert_eq!(app.mode, AppMode::Dialog, "a pasted line break never saves");
        assert!(!path.exists());

        press(&mut app, KeyCode::Enter);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF-"));
    });
}

/// Dialogs without a text input ignore a paste.
#[test]
fn a_dialog_without_input_ignores_a_paste() {
    with_temp_dir(|| {
        let mut app = card_detail("L");
        assert_eq!(app.mode, AppMode::Dialog);
        paste(&mut app, "n\n");
        assert_eq!(app.mode, AppMode::Dialog);
        assert_eq!(label_names(&app), ["bug"]);
    });
}

/// The search query takes a paste as one line, behind what was typed.
#[test]
fn the_search_query_takes_a_paste_as_one_line() {
    with_temp_dir(|| {
        let mut app = board_view("/");
        assert_eq!(app.mode, AppMode::Command);
        press(&mut app, KeyCode::Char('>'));
        paste(&mut app, PASTED);
        assert_eq!(app.mode, AppMode::Command);
        assert_eq!(app.search_query, format!(">{LINE}"));
    });
}
