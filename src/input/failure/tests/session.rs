//! A failing write refuses one operation; the session, the open input and
//! the board as the disk has it all survive.

use super::*;
use crate::test_support::{block, with_temp_dir};

#[test]
fn failed_description_save_keeps_the_editor_and_its_text() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('e'));
        type_text(&mut app, "draft");
        let blocked = block(&card_path(&app));

        ctrl(&mut app, 's');
        assert_mode(&app, AppMode::Insert);
        assert_toast(&app, "Not saved: IO error: ");
        assert_eq!(editor_text(&app), "draft");
        assert_eq!(card(&app).description, "");

        ctrl(&mut app, 'q');
        assert_mode(&app, AppMode::Insert);
        assert_eq!(editor_text(&app), "draft");

        // The failed saves left the text unsaved: Esc still asks.
        press(&mut app, KeyCode::Esc);
        assert_mode(&app, AppMode::Dialog);
        press(&mut app, KeyCode::Char('n'));
        assert_mode(&app, AppMode::Insert);

        blocked.lift();
        assert_matches_disk(&app);
        ctrl(&mut app, 'q');
        assert_mode(&app, AppMode::CardDetail);
        assert_eq!(card(&app).description, "draft");
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_card_add_keeps_the_title_input() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "Fresh");
        let board_dir = paths::board_dir(&app.board().unwrap().meta.id);
        let blocked = block(&board_dir);

        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "Fresh");
        assert_toast(&app, "Not saved: ");
        assert_eq!(app.board().unwrap().cards.len(), 1);
        assert_eq!(card(&app).title, "Card", "selection did not follow");

        blocked.lift();
        assert_matches_disk(&app);
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Normal);
        assert_eq!(card(&app).title, "Fresh");
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_card_rename_keeps_the_title_input() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let blocked = block(&card_path(&app));
        press(&mut app, KeyCode::Char('t'));
        type_text(&mut app, "!");

        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "Card!");
        assert_toast(&app, "Not saved: ");
        assert_eq!(card(&app).title, "Card");
        assert!(card(&app).history.is_empty(), "no 'Edited title' entry");

        blocked.lift();
        assert_matches_disk(&app);
        press(&mut app, KeyCode::Enter);
        assert_eq!(card(&app).title, "Card!");
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_card_move_keeps_the_card_in_place() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let blocked = block(&card_path(&app));
        key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Not saved: ");
        let board = app.board().unwrap();
        assert_eq!((board.selected_list, board.lists[0].card_ids.len()), (0, 1));
        blocked.lift();
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_list_ops_leave_the_lists_as_on_disk() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let names = |app: &App| -> Vec<String> {
            let board = app.board().unwrap();
            board.lists.iter().map(|l| l.name.clone()).collect()
        };
        let blocked = block(&board_json(&app));

        press(&mut app, KeyCode::Char('N'));
        type_text(&mut app, "Later");
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "Later");
        assert_toast(&app, "Not saved: ");
        press(&mut app, KeyCode::Esc);

        press(&mut app, KeyCode::Char('r'));
        type_text(&mut app, "!");
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "To Do!");
        press(&mut app, KeyCode::Esc);

        app.status_message = None;
        press(&mut app, KeyCode::Char('>'));
        assert_toast(&app, "Not saved: ");
        assert_eq!(app.board().unwrap().selected_list, 0);

        // A dialog's command: the dialog closes as answered, the toast tells.
        app.status_message = None;
        press(&mut app, KeyCode::Char('A'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Not saved: ");

        assert_eq!(names(&app), ["To Do", "Done"]);
        blocked.lift();
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_label_create_keeps_the_name_input() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "bug");
        let blocked = block(&board_json(&app));

        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "bug");
        assert_toast(&app, "Not saved: ");
        assert!(app.board().unwrap().meta.labels.is_empty());

        blocked.lift();
        assert_matches_disk(&app);
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(app.board().unwrap().meta.labels.len(), 1);
        assert_matches_disk(&app);
    });
}

#[test]
fn failed_label_toggle_leaves_the_card_unlabeled() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        app.apply(crate::command::Command::DefineLabel {
            name: "bug".into(),
            color: crate::model::label::LabelColor::Red,
        })
        .unwrap();
        let blocked = block(&card_path(&app));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert!(card(&app).label_ids.is_empty());
        blocked.lift();
        assert_matches_disk(&app);
    });
}

/// The selector: one board "Test", nothing open.
fn app_in_selector() -> App {
    board_store::create_board("Test".into()).unwrap();
    App::new(None).unwrap()
}

#[test]
fn failed_board_create_keeps_the_name_input() {
    with_temp_dir(|| {
        let mut app = app_in_selector();
        press(&mut app, KeyCode::Char('n'));
        type_text(&mut app, "Next");
        let blocked = block(&paths::boards_dir());

        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "Next");
        assert_toast(&app, "Could not create board: ");
        assert_eq!(app.boards.len(), 1);

        blocked.lift();
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(status(&app), "Created board 'Next'");
        assert_eq!(app.boards.len(), 2);
    });
}

#[test]
fn failed_board_rename_keeps_the_name_input() {
    with_temp_dir(|| {
        let mut app = app_in_selector();
        let id = app.boards[0].id.clone();
        let blocked = block(&paths::board_meta_path(&id));
        press(&mut app, KeyCode::Char('r'));
        type_text(&mut app, "!");

        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Insert);
        assert_eq!(line_buffer(&app), "Test!");
        assert_toast(&app, "Could not rename board: ");
        assert_eq!(app.boards[0].name, "Test");

        blocked.lift();
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(board_store::load_board(&id).unwrap().name, "Test!");
        assert_eq!(app.boards[0].name, "Test!");
        assert_eq!(status(&app), "Renamed board to 'Test!'");
    });
}

#[test]
fn an_unreadable_board_toasts_instead_of_opening() {
    with_temp_dir(|| {
        let mut app = app_in_selector();
        let blocked = block(&paths::board_meta_path(&app.boards[0].id));
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::BoardSelector);
        assert!(app.editor.is_none());
        assert_toast(&app, "Could not open board: IO error: ");

        blocked.lift();
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Normal);
    });
}

/// The board view needs a board, so closing lands in the selector even when
/// the board list cannot be read.
#[test]
fn closing_a_board_reaches_the_selector_when_listing_fails() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let blocked = block(&paths::boards_dir());
        press(&mut app, KeyCode::Char('b'));
        assert_mode(&app, AppMode::BoardSelector);
        assert!(app.editor.is_none());
        assert_toast(&app, "Could not list boards: IO error: ");
        assert_eq!(app.boards.len(), 1, "the last listing stays");

        blocked.lift();
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Normal);
    });
}

/// A board move renumbers board after board. When a write fails after an
/// earlier one landed — disk full, say: reads still work — the selector
/// re-reads the listing and shows the order the disk has. A read-only board
/// directory stands in for the full disk, so root (who may write anyway)
/// skips this test.
#[test]
fn a_partly_failed_board_move_shows_the_order_on_disk() {
    use std::fs::{Permissions, metadata, set_permissions};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    with_temp_dir(|| {
        if metadata(paths::base_dir()).unwrap().uid() == 0 {
            return;
        }
        // Display order C, A, B — unlike the creation order, which breaks
        // rank ties.
        for (name, position) in [("A", 2.0), ("B", 3.0), ("C", 1.0)] {
            let mut meta = board_store::create_board(name.into()).unwrap();
            meta.position = position;
            board_store::save_board(&meta).unwrap();
        }
        let mut app = App::new(None).unwrap();
        let names = |boards: &[crate::model::board::BoardMeta]| -> Vec<String> {
            boards.iter().map(|b| b.name.clone()).collect()
        };
        assert_eq!(names(&app.boards), ["C", "A", "B"]);
        // Moving C down writes A (rank 1), then C (rank 2), which fails.
        let c_dir = paths::board_dir(&app.boards[0].id);
        let chmod = |mode| set_permissions(&c_dir, Permissions::from_mode(mode)).unwrap();
        chmod(0o500);
        key(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
        chmod(0o700);

        assert_toast(&app, "Could not move board: ");
        let disk = board_store::list_boards().unwrap();
        assert_eq!(names(&disk), ["A", "C", "B"], "A landed, C did not");
        assert_eq!(names(&app.boards), names(&disk));
    });
}

/// What the event loop sees: a recoverable failure becomes a toast and
/// `Ok`; a fatal one comes back as the error, which ends the session.
#[test]
fn only_fatal_failures_reach_the_event_loop() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        let full = anyhow::Error::from(full).context("Not saved");
        assert!(crate::input::settle(&mut app, Err(full)).is_ok());
        assert_eq!(status(&app), "Not saved: no storage space");

        app.status_message = None;
        let gate = crate::storage::StorageError::VersionTooNew {
            found: 2,
            supported: 1,
        };
        assert!(crate::input::settle(&mut app, Err(gate.into())).is_err());
        assert_eq!(status(&app), "", "no toast: the session ends");
    });
}
