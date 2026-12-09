//! The failure policy: its classification, and storage failures injected
//! under a live session and driven through `input::handle_input`.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::Value;

use crate::app::{App, AppMode};
use crate::board_editor::BoardEditor;
use crate::input::handle_input;
use crate::insert::markdown_editor::MarkdownEditor;
use crate::model::card::Card;
use crate::storage::{board_store, paths};

mod actions;
mod classify;
mod dialogs;
mod session;
mod web_export;

/// A board "Test" with the lists "To Do" (one card "Card") and "Done",
/// open in the board view.
fn app_on_board() -> App {
    let mut meta = board_store::create_board("Test".into()).unwrap();
    let todo = crate::test_support::add_list(&mut meta, "To Do");
    crate::test_support::add_list(&mut meta, "Done");
    crate::test_support::put_cards(&meta.id, &todo, &mut [Card::new("Card".into())]);
    App::new(Some(meta.id)).unwrap()
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    handle_input(app, KeyEvent::new(code, modifiers)).expect("no failure is fatal here");
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::empty());
}

fn ctrl(app: &mut App, c: char) {
    key(app, KeyCode::Char(c), KeyModifiers::CONTROL);
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

fn status(app: &App) -> &str {
    app.status_message.as_ref().map_or("", |(s, _)| s.as_str())
}

fn assert_toast(app: &App, prefix: &str) {
    assert!(status(app).starts_with(prefix), "toast: {:?}", status(app));
}

fn line_buffer(app: &App) -> &str {
    app.insert.as_ref().and_then(|h| h.line_buffer()).unwrap()
}

fn editor_text(app: &App) -> String {
    app.insert
        .as_ref()
        .and_then(|h| h.as_any().downcast_ref::<MarkdownEditor>())
        .expect("description editor open")
        .input
        .current_text()
}

fn card(app: &App) -> &Card {
    app.board().unwrap().current_card().unwrap()
}

fn card_path(app: &App) -> PathBuf {
    let board = app.board().unwrap();
    paths::card_path(&board.meta.id, board.current_card_id().unwrap())
}

fn board_json(app: &App) -> PathBuf {
    paths::board_meta_path(&app.board().unwrap().meta.id)
}

fn json(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// The open board shows exactly what a fresh load from disk yields: every
/// persisted field of the board and its cards, and the derived lists.
fn assert_matches_disk(app: &App) {
    let shown = app.board().unwrap();
    let disk = BoardEditor::load(&shown.meta.id).unwrap();
    let disk = disk.board();
    assert_eq!(json(&shown.meta), json(&disk.meta));
    let mut shown_ids: Vec<_> = shown.cards.keys().collect();
    let mut disk_ids: Vec<_> = disk.cards.keys().collect();
    shown_ids.sort();
    disk_ids.sort();
    assert_eq!(shown_ids, disk_ids);
    for (id, card) in &shown.cards {
        assert_eq!(json(card), json(&disk.cards[id]), "card {id}");
    }
    let lists = |b: &crate::app::LoadedBoard| -> Vec<_> {
        b.lists
            .iter()
            .map(|l| (l.id.clone(), l.name.clone(), l.card_ids.clone()))
            .collect()
    };
    assert_eq!(lists(shown), lists(disk));
}

fn assert_mode(app: &App, mode: AppMode) {
    assert_eq!(app.mode, mode);
}
