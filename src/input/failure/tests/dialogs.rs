//! Every dialog with a command or side effect, once landing and once failing
//! (ADR-0033): the toast is the effect's own report or the failure, the
//! follow-up and any listing show the state the effect left, and the board
//! is as the disk has it.

use super::*;
use crate::model::id::ListId;
use crate::model::label::{Label, LabelColor};
use crate::test_support::{add_list, block, put_cards, with_temp_dir};

/// The full screen as text, one line per row.
fn screen(app: &App) -> String {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| crate::ui::render(frame, app))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let area = buffer.area;
    (0..area.height)
        .map(|y| (0..area.width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect::<Vec<String>>()
        .join("\n")
}

/// `row` is listed, behind the selection marker if `selected`.
fn assert_row(app: &App, row: &str, selected: bool) {
    let text = screen(app);
    let marked = format!("» {row}");
    let found = text
        .lines()
        .any(|l| l.contains(row) && l.contains(&marked) == selected);
    assert!(found, "row {row:?} (selected: {selected}) in\n{text}");
}

fn assert_no_row(app: &App, row: &str) {
    let text = screen(app);
    assert!(!text.contains(row), "{row:?} still listed in\n{text}");
}

fn clear_status(app: &mut App) {
    app.status_message = None;
}

/// The board "Test": "To Do" with the active card "Card" and the archived
/// cards `archived`, then "Done", then the archived lists `lists`, each with
/// one card "<name> card"; the labels "bug" and "defect". Open in the board view.
fn board_with(archived: &[&str], lists: &[&str]) -> App {
    let mut meta = board_store::create_board("Test".into()).unwrap();
    meta.labels = vec![
        Label::new("bug".into(), LabelColor::Red),
        Label::new("defect".into(), LabelColor::Blue),
    ];
    board_store::save_board(&meta).unwrap();
    let todo = add_list(&mut meta, "To Do");
    add_list(&mut meta, "Done");
    let mut cards = vec![Card::new("Card".into())];
    cards.extend(archived.iter().map(|title| {
        let mut card = Card::new((*title).into());
        card.archived = true;
        card
    }));
    put_cards(&meta.id, &todo, &mut cards);
    for name in lists {
        let id = add_list(&mut meta, name);
        meta.lists.last_mut().unwrap().archived = true;
        board_store::save_board(&meta).unwrap();
        put_cards(&meta.id, &id, &mut [Card::new(format!("{name} card"))]);
    }
    App::new(Some(meta.id)).unwrap()
}

fn card_named(app: &App, title: &str) -> Card {
    let board = app.board().unwrap();
    board
        .cards
        .values()
        .find(|c| c.title == title)
        .unwrap()
        .clone()
}

fn path_of(app: &App, title: &str) -> PathBuf {
    paths::card_path(&app.board().unwrap().meta.id, &card_named(app, title).id)
}

fn list_id(app: &App, name: &str) -> ListId {
    let board = app.board().unwrap();
    board
        .meta
        .lists
        .iter()
        .find(|l| l.name == name)
        .unwrap()
        .id
        .clone()
}

fn label_names(app: &App) -> Vec<String> {
    let labels = &app.board().unwrap().meta.labels;
    labels.iter().map(|l| l.name.clone()).collect()
}

// --- Confirmations in the board view ---

#[test]
fn archiving_a_card_reports_it_or_leaves_it() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &[]);
        let blocked = block(&card_path(&app));
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Not saved: ");
        assert!(!card(&app).archived);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Archived card 'Card'");
        assert!(card_named(&app, "Card").archived);
        assert_matches_disk(&app);
    });
}

#[test]
fn archiving_a_list_reports_it_or_leaves_it() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &[]);
        let blocked = block(&board_json(&app));
        press(&mut app, KeyCode::Char('A'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Not saved: ");
        assert_eq!(app.board().unwrap().lists.len(), 2);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('A'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Archived list 'To Do'");
        assert_eq!(app.board().unwrap().lists.len(), 1);
        assert_matches_disk(&app);
    });
}

#[test]
fn clearing_a_due_date_reports_it_or_leaves_it() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &[]);
        let card_id = card(&app).id.clone();
        let date = chrono::NaiveDate::from_ymd_opt(2030, 1, 2).unwrap();
        app.apply(crate::command::Command::SetDueDate { card_id, date })
            .unwrap();
        let blocked = block(&card_path(&app));
        press(&mut app, KeyCode::Char('U'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Not saved: ");
        assert_eq!(card(&app).due_date, Some(date));
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('U'));
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(status(&app), "Cleared due date of 'Card'");
        assert_eq!(card(&app).due_date, None);
        assert_matches_disk(&app);
    });
}

#[test]
fn deleting_a_history_entry_reports_it_or_keeps_it() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &[]);
        let card_id = card(&app).id.clone();
        for title in ["Two", "Three"] {
            app.apply(crate::command::Command::EditCardTitle {
                card_id: card_id.clone(),
                title: title.into(),
            })
            .unwrap();
        }
        press(&mut app, KeyCode::Char('h'));
        assert_mode(&app, AppMode::Dialog);
        let blocked = block(&card_path(&app));
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_eq!(card(&app).history.len(), 2);
        blocked.lift();
        assert_matches_disk(&app);

        clear_status(&mut app);
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Deleted history entry");
        assert_eq!(card(&app).history.len(), 1);
        assert_matches_disk(&app);
    });
}

// --- Archived Cards ---

#[test]
fn restoring_an_archived_card_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = board_with(&["One", "Two"], &[]);
        press(&mut app, KeyCode::Char('v'));
        // Newest first.
        assert_row(&app, "Two (", true);
        assert_row(&app, "One (", false);

        let blocked = block(&path_of(&app, "Two"));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_row(&app, "Two (", true);
        assert_row(&app, "One (", false);
        assert!(card_named(&app, "Two").archived);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Restored card 'Two'");
        assert_no_row(&app, "Two (");
        assert_row(&app, "One (", true);
        assert!(!card_named(&app, "Two").archived);
        assert_matches_disk(&app);

        // The last one closes the listing.
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Restored card 'One'");
        assert_matches_disk(&app);
    });
}

#[test]
fn deleting_an_archived_card_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = board_with(&["One", "Two"], &[]);
        press(&mut app, KeyCode::Char('v'));
        press(&mut app, KeyCode::Down);
        let path = path_of(&app, "One");
        let blocked = block(&path);

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Could not delete card 'One': ");
        assert_row(&app, "One (", true);
        assert_row(&app, "Two (", false);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Deleted card 'One'");
        assert!(!path.exists());
        assert_no_row(&app, "One (");
        // The selection falls onto the row that is now last.
        assert_row(&app, "Two (", true);
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Deleted card 'Two'");
        assert_matches_disk(&app);
    });
}

// --- Archived Lists ---

#[test]
fn restoring_an_archived_list_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &["Old", "Older"]);
        press(&mut app, KeyCode::Char('V'));
        assert_row(&app, "Old (1 cards)", true);
        let blocked = block(&board_json(&app));

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_row(&app, "Old (1 cards)", true);
        assert_row(&app, "Older (1 cards)", false);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Restored list 'Old'");
        assert_row(&app, "Older (1 cards)", true);
        let shown: Vec<_> = app.board().unwrap().lists.iter().map(|l| &l.name).collect();
        assert_eq!(shown, ["To Do", "Done", "Old"]);
        assert_matches_disk(&app);
    });
}

#[test]
fn deleting_an_archived_list_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = board_with(&[], &["Old", "Older"]);
        let old = list_id(&app, "Old");
        press(&mut app, KeyCode::Char('V'));
        let blocked = block(&path_of(&app, "Old card"));

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Could not delete list 'Old': ");
        assert_row(&app, "Old (1 cards)", true);
        assert_row(&app, "Older (1 cards)", false);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Deleted list 'Old'");
        assert_no_row(&app, "Old (");
        assert_row(&app, "Older (1 cards)", true);
        let meta = &app.board().unwrap().meta;
        assert!(meta.lists.iter().all(|l| l.id != old));
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('x'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Deleted list 'Older'");
        assert_matches_disk(&app);
    });
}

// --- Label Manager ---

/// The manager on `bug` (row 0) of "bug", "defect".
fn in_label_manager() -> App {
    let mut app = board_with(&[], &[]);
    press(&mut app, KeyCode::Char('L'));
    assert_mode(&app, AppMode::Dialog);
    assert_row(&app, " bug ", true);
    app
}

#[test]
fn deleting_a_label_reports_it_or_keeps_it_selected() {
    with_temp_dir(|| {
        let mut app = in_label_manager();
        let blocked = block(&board_json(&app));
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_eq!(label_names(&app), ["bug", "defect"]);
        assert_row(&app, " bug ", true);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Deleted label 'bug'");
        assert_eq!(label_names(&app), ["defect"]);
        assert_row(&app, " defect ", true);
        assert_matches_disk(&app);
    });
}

#[test]
fn merging_labels_reports_it_or_keeps_both() {
    with_temp_dir(|| {
        let mut app = in_label_manager();
        let rename_onto_defect = |app: &mut App| {
            press(app, KeyCode::Char('e'));
            for _ in 0.."bug".len() {
                press(app, KeyCode::Backspace);
            }
            type_text(app, "defect");
            press(app, KeyCode::Enter);
            assert_mode(app, AppMode::Dialog);
            press(app, KeyCode::Char('y'));
        };
        let blocked = block(&board_json(&app));
        rename_onto_defect(&mut app);
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_eq!(label_names(&app), ["bug", "defect"]);
        blocked.lift();
        assert_matches_disk(&app);

        // The survivor is selected, where the merge left it.
        rename_onto_defect(&mut app);
        assert_eq!(status(&app), "Merged into label 'defect'");
        assert_eq!(label_names(&app), ["defect"]);
        assert_row(&app, " defect ", true);
        assert_matches_disk(&app);
    });
}

#[test]
fn reordering_labels_moves_the_selection_only_with_the_label() {
    with_temp_dir(|| {
        let mut app = in_label_manager();
        let blocked = block(&board_json(&app));
        key(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_eq!(label_names(&app), ["bug", "defect"]);
        assert_row(&app, " bug ", true);
        blocked.lift();
        assert_matches_disk(&app);

        clear_status(&mut app);
        key(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
        assert_eq!(status(&app), "", "the move shows for itself");
        assert_eq!(label_names(&app), ["defect", "bug"]);
        assert_row(&app, " bug ", true);
        assert_matches_disk(&app);
    });
}

#[test]
fn recoloring_a_label_reports_the_color_or_keeps_it() {
    with_temp_dir(|| {
        let mut app = in_label_manager();
        let color = |app: &App| app.board().unwrap().meta.labels[0].color;
        let blocked = block(&board_json(&app));
        press(&mut app, KeyCode::Char('c'));
        assert_toast(&app, "Not saved: ");
        assert_eq!(color(&app), LabelColor::Red);
        // The color picker, Enter on the color it opens with.
        press(&mut app, KeyCode::Char('C'));
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Not saved: ");
        assert_eq!(color(&app), LabelColor::Red);
        assert_row(&app, " bug ", true);
        blocked.lift();
        assert_matches_disk(&app);

        press(&mut app, KeyCode::Char('c'));
        let cycled = LabelColor::Red.next();
        assert_eq!(
            status(&app),
            format!("Label color set to {}", cycled.display_name())
        );
        assert_eq!(color(&app), cycled);
        press(&mut app, KeyCode::Char('C'));
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Label color set to ");
        assert_row(&app, " bug ", true);
        assert_matches_disk(&app);
    });
}

// --- Board Selector ---

/// The selector over the active boards `active` and the archived `archived`,
/// each archived board with one card.
fn selector_with(active: &[&str], archived: &[&str]) -> App {
    for name in active {
        crate::board_directory::create((*name).into()).unwrap();
    }
    for name in archived {
        let mut meta = crate::board_directory::create((*name).into()).unwrap();
        let list = add_list(&mut meta, "List");
        put_cards(&meta.id, &list, &mut [Card::new("Card".into())]);
        crate::board_directory::archive(&meta.id).unwrap();
    }
    App::new(None).unwrap()
}

fn archived_id(name: &str) -> crate::model::id::BoardId {
    let archived = crate::board_directory::list_archived().unwrap();
    archived.into_iter().find(|b| b.name == name).unwrap().id
}

fn board_names(app: &App) -> Vec<String> {
    app.boards.iter().map(|b| b.name.clone()).collect()
}

/// The selector's list is the boards on disk.
fn assert_boards_match_disk(app: &App) {
    let disk = crate::board_directory::list().unwrap();
    assert_eq!(json(&app.boards), json(&disk));
}

#[test]
fn archiving_a_board_reports_it_or_keeps_it() {
    with_temp_dir(|| {
        let mut app = selector_with(&["Keep", "Go"], &[]);
        press(&mut app, KeyCode::Down);
        let blocked = block(&paths::board_meta_path(&app.boards[1].id));
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::BoardSelector);
        assert_toast(&app, "Could not archive board: ");
        blocked.lift();
        assert_eq!(board_names(&app), ["Keep", "Go"]);

        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(status(&app), "Archived board 'Go'");
        assert_eq!(board_names(&app), ["Keep"]);
        assert_eq!(app.selected_board_idx, 0);
        assert_boards_match_disk(&app);
    });
}

#[test]
fn restoring_an_archived_board_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = selector_with(&["Keep"], &["Old", "Older"]);
        press(&mut app, KeyCode::Char('v'));
        assert_row(&app, "Old ", true);
        // An unreadable card: the board cannot be loaded to restore it.
        let old = archived_id("Old");
        let cards = crate::storage::card_store::load_all_cards(&old).unwrap();
        let card = cards.into_keys().next().unwrap();
        let blocked = block(&paths::card_path(&old, &card));

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_toast(&app, "Could not restore board: ");
        assert_row(&app, "Old ", true);
        assert_row(&app, "Older ", false);
        assert_eq!(board_names(&app), ["Keep"]);
        blocked.lift();

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Restored board 'Old'");
        assert_row(&app, "Older ", true);
        assert_eq!(board_names(&app), ["Keep", "Old"]);
        assert_boards_match_disk(&app);

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(status(&app), "Restored board 'Older'");
        assert_boards_match_disk(&app);
    });
}

#[test]
fn deleting_an_archived_board_relists_what_is_left() {
    with_temp_dir(|| {
        let mut app = selector_with(&["Keep"], &["Old", "Older"]);
        let old_dir = paths::board_dir(&archived_id("Old"));
        press(&mut app, KeyCode::Char('v'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::Dialog);
        assert_eq!(status(&app), "Deleted board 'Old'");
        assert!(!old_dir.exists());
        assert_no_row(&app, " Old ");
        assert_row(&app, "Older ", true);

        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(status(&app), "Deleted board 'Older'");
        assert!(crate::board_directory::list_archived().unwrap().is_empty());
        assert_boards_match_disk(&app);
    });
}

/// An unreadable `board.json` cannot be named, so it is not deleted — and
/// the archived boards cannot be listed either: back to the selector.
#[test]
fn a_failed_archived_board_delete_closes_an_unreadable_listing() {
    with_temp_dir(|| {
        let mut app = selector_with(&["Keep"], &["Old"]);
        let old = archived_id("Old");
        press(&mut app, KeyCode::Char('v'));
        let blocked = block(&paths::board_meta_path(&old));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('y'));
        assert_mode(&app, AppMode::BoardSelector);
        assert_toast(&app, "Could not delete board: ");
        blocked.lift();
        assert!(paths::board_dir(&old).exists());
        assert_eq!(crate::board_directory::list_archived().unwrap().len(), 1);
        assert_boards_match_disk(&app);
    });
}

#[test]
fn configuring_a_board_reports_it_or_keeps_the_settings() {
    with_temp_dir(|| {
        let mut app = selector_with(&["Test"], &[]);
        let id = app.boards[0].id.clone();
        let before = app.boards[0].accent_color;
        let blocked = block(&paths::board_meta_path(&id));
        press(&mut app, KeyCode::Char('C'));
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::BoardSelector);
        assert_toast(&app, "Could not configure board: ");
        assert_eq!(app.boards[0].accent_color, before);
        blocked.lift();
        assert_boards_match_disk(&app);

        press(&mut app, KeyCode::Char('C'));
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Enter);
        assert_mode(&app, AppMode::BoardSelector);
        assert_eq!(status(&app), "Board configuration saved");
        assert_ne!(app.boards[0].accent_color, before);
        assert_boards_match_disk(&app);
    });
}
