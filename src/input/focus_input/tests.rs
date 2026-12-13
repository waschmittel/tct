//! The focus view and the full-screen editor through `handle_input`:
//! opening, closing, settings, heading jumps, the hand-over between view
//! and editor.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::app::{App, AppMode};
use crate::input::handle_input;
use crate::insert::markdown_editor::MarkdownEditor;
use crate::model::card::Card;
use crate::storage::board_store;
use crate::test_support::with_temp_dir;
use crate::text_units::Cursor;

const DOC: &str = "intro\n# One\na\nb\n## Two\nc\n# Three\nd";

fn app() -> App {
    let mut meta = board_store::create_board("Test".into()).unwrap();
    let list = crate::test_support::add_list(&mut meta, "To Do");
    let mut card = Card::new("Card".into());
    card.description = DOC.into();
    crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));
    App::new(Some(meta.id)).unwrap()
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    handle_input(app, KeyEvent::new(code, modifiers)).unwrap();
    render(app);
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

/// Tall enough that the view starts at the top and a jump to the last
/// heading is clamped by the last page.
fn render(app: &App) {
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    terminal.draw(|f| crate::ui::render(f, app)).unwrap();
}

fn editor(app: &App) -> &MarkdownEditor {
    app.insert
        .as_ref()
        .and_then(|h| h.as_any().downcast_ref::<MarkdownEditor>())
        .expect("the description editor")
}

fn reading(app: &App) -> usize {
    app.focus.as_ref().unwrap().reading()
}

#[test]
fn z_opens_and_esc_returns_to_where_it_was_opened() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.mode, AppMode::Focus);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.focus.is_none());

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.mode, AppMode::Focus);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::CardDetail);
    });
}

#[test]
fn z_without_a_card_does_nothing() {
    with_temp_dir(|| {
        let meta = board_store::create_board("Empty".into()).unwrap();
        let mut app = App::new(Some(meta.id)).unwrap();
        press(&mut app, KeyCode::Char('z'));
        assert_eq!(app.mode, AppMode::Normal);
    });
}

#[test]
fn settings_toggle_and_persist_where_they_are_offered() {
    with_temp_dir(|| {
        let mut app = app();
        let id = app.board().unwrap().meta.id.clone();
        let toast = |app: &App| app.status_message.as_ref().unwrap().0.clone();
        press(&mut app, KeyCode::Char('E'));
        assert_eq!(toast(&app), "Descriptions open full screen");
        assert!(board_store::load_board(&id).unwrap().focus_editor);

        // Pinning the outline is focus mode's own: no `T` outside it.
        press(&mut app, KeyCode::Char('T'));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('T'));
        assert!(!board_store::load_board(&id).unwrap().toc_pinned);

        // `t` and `F2` in the focus view…
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::Char('t'));
        assert_eq!(toast(&app), "Outline pinned");
        assert!(board_store::load_board(&id).unwrap().toc_pinned);
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::F(2));
        assert_eq!(toast(&app), "Outline shown while navigating");
        assert!(!board_store::load_board(&id).unwrap().toc_pinned);
        assert_eq!(app.mode, AppMode::Focus);
        assert!(
            app.focus.as_ref().unwrap().toc.navigating(),
            "still navigating"
        );
        press(&mut app, KeyCode::Esc);

        // …and `F2` or `Ctrl+O, t` in the focus editor, which stays open.
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::F(2));
        assert!(board_store::load_board(&id).unwrap().toc_pinned);
        key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
        press(&mut app, KeyCode::Char('t'));
        assert!(!board_store::load_board(&id).unwrap().toc_pinned);
        assert_eq!(app.mode, AppMode::Insert);
        assert!(editor(&app).toc().navigating(), "still navigating");
        assert!(!editor(&app).input.is_modified(), "nothing typed");
    });
}

#[test]
fn e_opens_the_popup_or_the_full_screen_editor_per_board() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('e'));
        assert!(!editor(&app).focus());
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('E'));
        press(&mut app, KeyCode::Char('e'));
        assert!(editor(&app).focus());
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Normal);
    });
}

#[test]
fn heading_keys_jump_and_show_the_contents_for_a_while() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::PageDown);
        assert_eq!(reading(&app), 1);
        assert!(app.focus.as_ref().unwrap().toc.visible());
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(reading(&app), 4);
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageDown);
        assert_eq!(reading(&app), 7, "past the last heading: the end");
        press(&mut app, KeyCode::PageUp);
        assert_eq!(reading(&app), 6, "back to the heading of the section");
        press(&mut app, KeyCode::Char('['));
        assert_eq!(reading(&app), 4);
        // Time hides the contents; other keys do at once.
        app.focus
            .as_mut()
            .unwrap()
            .toc
            .tick(std::time::Instant::now() + crate::outline::PEEK_TTL);
        assert!(!app.focus.as_ref().unwrap().toc.visible());
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::Char('j'));
        assert!(!app.focus.as_ref().unwrap().toc.visible());
    });
}

#[test]
fn the_navigator_jumps_with_arrows_and_letters_until_closed() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('z'));
        key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
        assert!(app.focus.as_ref().unwrap().toc.navigating());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(reading(&app), 4);
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(reading(&app), 1);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Focus, "Esc closes the navigator only");
        assert!(!app.focus.as_ref().unwrap().toc.visible());
        // Another key closes it and acts.
        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Char('?'));
        assert_eq!(app.mode, AppMode::Help);
        assert!(!app.focus.as_ref().unwrap().toc.visible());
    });
}

/// `e` edits from the reading line; leaving the editor reads on where its
/// cursor was, whether saved, unchanged or discarded.
#[test]
fn editing_from_the_view_hands_the_position_back_and_forth() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.mode, AppMode::Insert);
        assert!(editor(&app).focus(), "full screen, whatever the board says");
        assert_eq!(editor(&app).input.textarea.pos().row, 4);

        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Focus);
        assert_eq!(reading(&app), 6);

        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::PageUp);
        press(&mut app, KeyCode::Char('x'));
        key(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(app.mode, AppMode::Focus);
        assert_eq!(reading(&app), 4);
        assert!(
            app.board()
                .unwrap()
                .current_card()
                .unwrap()
                .description
                .contains("## xTwo")
        );

        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::PageUp);
        press(&mut app, KeyCode::Char('y'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Dialog);
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.mode, AppMode::Focus);
        assert_eq!(reading(&app), 1, "discarded: still where the cursor was");
    });
}

#[test]
fn the_view_survives_a_reload_and_quits_with_q() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('z'));
        app.reload_pending = true;
        app.on_tick();
        assert_eq!(app.mode, AppMode::Focus);
        render(&app);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.should_quit);
    });
}

#[test]
fn on_tick_expires_the_editors_contents() {
    with_temp_dir(|| {
        let mut app = app();
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::PageDown);
        assert!(editor(&app).toc().visible());
        app.insert
            .as_mut()
            .unwrap()
            .tick(std::time::Instant::now() + crate::outline::PEEK_TTL);
        assert!(!editor(&app).toc().visible());
    });
}

/// Two cards in one list; the second ("B") is selected.
fn app_on_second_card() -> (App, crate::model::id::BoardId, crate::model::id::ListId) {
    let mut meta = board_store::create_board("Test".into()).unwrap();
    let list = crate::test_support::add_list(&mut meta, "To Do");
    let mut cards = [Card::new("A".into()), Card::new("B".into())];
    cards[0].description = "about A".into();
    cards[1].description = DOC.into();
    crate::test_support::put_cards(&meta.id, &list, &mut cards);
    let mut app = App::new(Some(meta.id.clone())).unwrap();
    press(&mut app, KeyCode::Down);
    assert_eq!(app.board().unwrap().current_card().unwrap().title, "B");
    (app, meta.id, list)
}

fn reload(app: &mut App) {
    app.reload_pending = true;
    app.on_tick();
    render(app);
}

#[test]
fn without_headings_page_keys_scroll_a_page() {
    with_temp_dir(|| {
        let mut app = app();
        let text: String = (0..40).map(|i| format!("line {i}\n")).collect();
        let id = app.board().unwrap().current_card_id().cloned().unwrap();
        app.board_mut()
            .unwrap()
            .cards
            .get_mut(&id)
            .unwrap()
            .description = text;
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::PageDown);
        assert_eq!(
            app.focus.as_ref().unwrap().top(),
            4,
            "one viewport (12 rows less bars and fringes) down"
        );
        assert!(!app.focus.as_ref().unwrap().toc.visible());
        press(&mut app, KeyCode::Char('['));
        assert_eq!(app.focus.as_ref().unwrap().top(), 0);
    });
}

/// A reload keeps the selection by position: a card added above must not
/// swap the card being read (and then edited).
#[test]
fn the_view_keeps_its_card_across_a_reload() {
    with_temp_dir(|| {
        let (mut app, board, list) = app_on_second_card();
        press(&mut app, KeyCode::Char('z'));
        let mut first = Card::new("New first".into());
        first.list_id = list;
        first.position = -1.0;
        crate::storage::card_store::save_card(&board, &first).unwrap();
        reload(&mut app);
        assert_eq!(app.mode, AppMode::Focus);
        assert_eq!(app.focus_card().unwrap().title, "B");
        assert_eq!(app.board().unwrap().current_card().unwrap().title, "B");
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(
            editor(&app).card_id,
            app.focus.as_ref().unwrap().card().clone()
        );
    });
}

#[test]
fn the_view_closes_when_its_card_is_deleted_or_archived() {
    with_temp_dir(|| {
        let (mut app, board, _) = app_on_second_card();
        press(&mut app, KeyCode::Char('z'));
        let id = app.focus.as_ref().unwrap().card().clone();
        let mut card = crate::storage::card_store::load_card(&board, &id).unwrap();
        card.id = id.clone();
        card.archived = true;
        crate::storage::card_store::save_card(&board, &card).unwrap();
        reload(&mut app);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.focus.is_none());

        press(&mut app, KeyCode::Char('z'));
        let id = app.focus.as_ref().unwrap().card().clone();
        crate::storage::card_store::delete_card(&board, &id).unwrap();
        reload(&mut app);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.focus.is_none());
    });
}

/// The board itself going away under the view's help: back to the
/// selector, nothing of the view left behind.
#[test]
fn a_vanished_board_closes_the_view_under_its_help() {
    with_temp_dir(|| {
        let (mut app, board, _) = app_on_second_card();
        press(&mut app, KeyCode::Char('z'));
        press(&mut app, KeyCode::Char('?'));
        assert_eq!(app.mode, AppMode::Help);
        std::fs::remove_dir_all(crate::storage::paths::board_dir(&board)).unwrap();
        reload(&mut app);
        assert!(app.focus.is_none());
        assert_eq!(app.mode, AppMode::BoardSelector);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::BoardSelector);
    });
}
