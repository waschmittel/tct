//! Style goldens for the dialogs, through the real input → render path.
//! Each `<name>_styles` golden is the dialog's popup (found by its title)
//! with its style runs per row — colors are invisible in the text goldens
//! of `dialogs`. Dialogs that show RGB colors (board accent, label colors,
//! color preview) also pin their `_256` and `_linux_tty` forms.

use super::*;
use crate::dialog::Dialog;
use crate::model::board::BoardMeta;
use crate::model::id::LabelId;
use crate::term_caps::{ColorSupport, TermCaps};

/// The color tiers, by golden-name suffix.
fn tiers() -> [(&'static str, TermCaps); 3] {
    [
        ("", TermCaps::full()),
        ("_256", ansi256()),
        ("_linux_tty", TermCaps::linux_tty()),
    ]
}

/// `text` with every timestamp or date replaced by a placeholder of the same
/// width, so the style runs stay aligned with the text.
fn mask_stamps(text: &str) -> String {
    const MASK: &str = "YYYY-MM-DD HH:MM:SS";
    regex::Regex::new(r"\d{4}-\d{2}-\d{2}( \d{2}:\d{2}(:\d{2})?)?")
        .unwrap()
        .replace_all(text, |c: &regex::Captures| MASK[..c[0].len()].to_string())
        .into_owned()
}

/// The popup titled `title`, with styles, as golden `<name>_styles`; its
/// colors must be ones the app's tier can show.
fn assert_dialog(name: &str, app: &App, title: &str) {
    let buffer = render_to_buffer(app);
    let area = popup_titled(&buffer, title);
    match app.caps.color {
        ColorSupport::TrueColor => {}
        ColorSupport::Ansi256 => assert_colors_in(&buffer, area, no_rgb),
        ColorSupport::Ansi16 => assert_colors_in(&buffer, area, ansi16),
    }
    insta::assert_snapshot!(
        format!("{name}_styles"),
        mask_stamps(&styled_region(&buffer, area))
    );
}

/// [`assert_dialog`] in every color tier, on an app built by `open`.
fn assert_dialog_tiers(name: &str, title: &str, open: impl Fn(TermCaps) -> App) {
    for (suffix, caps) in tiers() {
        assert_dialog(&format!("{name}{suffix}"), &open(caps), title);
    }
}

fn app_on(id: &BoardId, caps: TermCaps) -> App {
    let mut app = App::new(Some(id.clone())).unwrap();
    app.caps = caps;
    app
}

fn keys(app: &mut App, codes: &[KeyCode]) {
    for &code in codes {
        press(app, code);
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// A board with a card but no labels.
fn seed_board_without_labels() -> BoardId {
    let mut meta = BoardMeta::new("Plain".into());
    board_store::save_board(&meta).unwrap();
    let todo = crate::test_support::add_list(&mut meta, "To Do");
    crate::test_support::put_cards(&meta.id, &todo, &mut [Card::new("Task".into())]);
    meta.id
}

// --- Label picker / filter / manager ---
// `seed_board_with_multiple_labels`: bug, feature, docs, urgent; the
// selected card carries bug and urgent.

#[test]
fn label_picker_styles() {
    with_temp_dir(|| {
        let id = seed_board_with_multiple_labels();
        assert_dialog_tiers("label_picker_first", " Labels ", |caps| {
            let mut app = app_on(&id, caps);
            press(&mut app, KeyCode::Char('l'));
            app
        });
        // Selected unmarked (docs) and marked (urgent) rows.
        for (name, downs) in [("label_picker_middle", 2), ("label_picker_last", 3)] {
            let mut app = app_on(&id, TermCaps::full());
            press(&mut app, KeyCode::Char('l'));
            keys(&mut app, &vec![KeyCode::Down; downs]);
            assert_dialog(name, &app, " Labels ");
        }
    });
}

#[test]
fn label_picker_empty_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_board_without_labels(), TermCaps::full());
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.mode, AppMode::Dialog);
        assert_dialog("label_picker_empty", &app, " Labels ");
    });
}

#[test]
fn label_filter_styles() {
    with_temp_dir(|| {
        let id = seed_board_with_multiple_labels();
        let mut app = app_on(&id, TermCaps::full());
        press(&mut app, KeyCode::Char('f'));
        assert_dialog("label_filter_none", &app, " Filter by label ");
        // Filter by feature, reopen: feature is marked, the selection elsewhere.
        keys(
            &mut app,
            &[KeyCode::Down, KeyCode::Enter, KeyCode::Char('f')],
        );
        assert_dialog("label_filter_active", &app, " Filter by label ");
        press(&mut app, KeyCode::Down);
        assert_dialog("label_filter_active_selected", &app, " Filter by label ");
    });
}

#[test]
fn label_manager_styles() {
    with_temp_dir(|| {
        let id = seed_board_with_multiple_labels();
        assert_dialog_tiers("label_manager_first", " Label Manager ", |caps| {
            let mut app = app_on(&id, caps);
            press(&mut app, KeyCode::Char('L'));
            app
        });
        for (name, downs) in [("label_manager_middle", 2), ("label_manager_last", 3)] {
            let mut app = app_on(&id, TermCaps::full());
            press(&mut app, KeyCode::Char('L'));
            keys(&mut app, &vec![KeyCode::Down; downs]);
            assert_dialog(name, &app, " Label Manager ");
        }
        let mut app = app_on(&seed_board_without_labels(), TermCaps::full());
        press(&mut app, KeyCode::Char('L'));
        assert_dialog("label_manager_empty", &app, " Label Manager ");
    });
}

// --- Color picker ---

#[test]
fn board_configuration_styles() {
    with_temp_dir(|| {
        seed_selector_boards();
        let open = |caps| {
            let mut app = App::new(None).unwrap();
            app.caps = caps;
            press(&mut app, KeyCode::Char('C'));
            assert_eq!(app.mode, AppMode::Dialog);
            app
        };
        assert_dialog_tiers("board_configuration_hue", " Board Configuration ", open);
        let mut app = open(TermCaps::full());
        press(&mut app, KeyCode::Down);
        assert_dialog(
            "board_configuration_saturation",
            &app,
            " Board Configuration ",
        );
        // The last row: its active choice takes the accent.
        keys(&mut app, &[KeyCode::Down, KeyCode::Down]);
        assert_dialog(
            "board_configuration_new_items",
            &app,
            " Board Configuration ",
        );
        press(&mut app, KeyCode::Left);
        assert_dialog(
            "board_configuration_new_items_top",
            &app,
            " Board Configuration ",
        );
        // Off its row, the active choice is white.
        press(&mut app, KeyCode::Up);
        assert_dialog(
            "board_configuration_new_items_unfocused",
            &app,
            " Board Configuration ",
        );
    });
}

#[test]
fn label_color_styles() {
    with_temp_dir(|| {
        let id = seed_board_with_multiple_labels();
        assert_dialog_tiers("label_color", " Label Color ", |caps| {
            let mut app = app_on(&id, caps);
            keys(&mut app, &[KeyCode::Char('L'), KeyCode::Char('C')]);
            app
        });
    });
}

// --- Archived boards / lists / cards ---

#[test]
fn archived_boards_styles() {
    with_temp_dir(|| {
        let mut app = App::new(None).unwrap();
        press(&mut app, KeyCode::Char('v'));
        assert_dialog("archived_boards_empty", &app, " Archived Boards ");

        // Each board in its own accent color.
        for name in ["Keep", "Old one", "Old two", "Old three"] {
            crate::board_directory::create(name.into()).unwrap();
        }
        for board in crate::board_directory::list().unwrap().iter().skip(1) {
            crate::board_directory::archive(&board.id).unwrap();
        }
        let open = |caps| {
            let mut app = App::new(None).unwrap();
            app.caps = caps;
            press(&mut app, KeyCode::Char('v'));
            assert_eq!(app.mode, AppMode::Dialog);
            app
        };
        assert_dialog_tiers("archived_boards_first", " Archived Boards ", open);
        let mut app = open(TermCaps::full());
        press(&mut app, KeyCode::Down);
        assert_dialog("archived_boards_middle", &app, " Archived Boards ");
        press(&mut app, KeyCode::Down);
        assert_dialog("archived_boards_last", &app, " Archived Boards ");
    });
}

/// Lists of 2, 1 and 0 cards: plural, singular and zero counts.
fn seed_three_lists() -> BoardId {
    let mut meta = BoardMeta::new("Lists".into());
    board_store::save_board(&meta).unwrap();
    let todo = crate::test_support::add_list(&mut meta, "To Do");
    let done = crate::test_support::add_list(&mut meta, "Done");
    crate::test_support::add_list(&mut meta, "Later");
    let mut cards = [Card::new("One".into()), Card::new("Two".into())];
    crate::test_support::put_cards(&meta.id, &todo, &mut cards);
    crate::test_support::put_cards(&meta.id, &done, &mut [Card::new("Three".into())]);
    meta.id
}

#[test]
fn archived_lists_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_three_lists(), TermCaps::full());
        for _ in 0..3 {
            keys(&mut app, &[KeyCode::Char('A'), KeyCode::Char('y')]);
        }
        press(&mut app, KeyCode::Char('V'));
        assert_dialog("archived_lists_first", &app, " Archived Lists ");
        keys(&mut app, &[KeyCode::Down, KeyCode::Down]);
        assert_dialog("archived_lists_last", &app, " Archived Lists ");
    });
}

#[test]
fn archived_cards_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_demo_board(), TermCaps::full());
        for _ in 0..2 {
            keys(&mut app, &[KeyCode::Char('a'), KeyCode::Char('y')]);
        }
        press(&mut app, KeyCode::Char('v'));
        assert_dialog("archived_cards_first", &app, " Archived Cards ");
        press(&mut app, KeyCode::Down);
        assert_dialog("archived_cards_last", &app, " Archived Cards ");
    });
}

// --- Confirmations ---

fn confirm_dialogs(board: &BoardMeta, label_id: LabelId) -> Vec<(&'static str, Box<dyn Dialog>)> {
    use crate::dialog::{
        confirm_archive_board::ConfirmArchiveBoard, confirm_archive_card::ConfirmArchiveCard,
        confirm_archive_list::ConfirmArchiveList, confirm_cancel_edit::ConfirmCancelEdit,
        confirm_clear_due_date::ConfirmClearDueDate, confirm_delete_board::ConfirmDeleteBoard,
        confirm_delete_label::ConfirmDeleteLabel, confirm_merge_label::ConfirmMergeLabel,
        confirm_restore_board::ConfirmRestoreBoard, confirm_restore_card::ConfirmRestoreCard,
        confirm_restore_list::ConfirmRestoreList,
    };
    use crate::model::list::CardList;
    vec![
        (
            "archive_board",
            Box::new(ConfirmArchiveBoard {
                board_name: board.name.clone(),
            }),
        ),
        ("archive_card", Box::new(ConfirmArchiveCard)),
        ("archive_list", Box::new(ConfirmArchiveList)),
        ("cancel_edit", Box::new(ConfirmCancelEdit)),
        ("clear_due_date", Box::new(ConfirmClearDueDate)),
        (
            "delete_board",
            Box::new(ConfirmDeleteBoard {
                board: board.clone(),
                selected: 0,
            }),
        ),
        (
            "delete_label",
            Box::new(ConfirmDeleteLabel {
                label_idx: 0,
                from_picker: false,
            }),
        ),
        (
            "merge_label",
            Box::new(ConfirmMergeLabel {
                label_id,
                label_idx: 0,
                name: "defect".into(),
                from_picker: false,
            }),
        ),
        (
            "restore_board",
            Box::new(ConfirmRestoreBoard {
                board: board.clone(),
                selected: 0,
            }),
        ),
        (
            "restore_card",
            Box::new(ConfirmRestoreCard {
                card: Card::new("Old card".into()),
                selected: 0,
            }),
        ),
        (
            "restore_list",
            Box::new(ConfirmRestoreList {
                list: CardList::new("Old list".into()),
                selected: 0,
            }),
        ),
    ]
}

/// Every confirmation kind; they only use the 16 ANSI colors, so every
/// tier renders them alike.
#[test]
fn confirm_styles() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let render = |caps, index: usize| {
            let mut app = app_on(&id, caps);
            let board = app.board().unwrap().meta.clone();
            let label_id = board.labels[0].id.clone();
            let (kind, dialog) = confirm_dialogs(&board, label_id).swap_remove(index);
            app.open_dialog(dialog);
            (kind, app)
        };
        let count = confirm_dialogs(&BoardMeta::new("x".into()), LabelId::generate()).len();
        for index in 0..count {
            let (kind, app) = render(TermCaps::full(), index);
            let title = format!(" {} ", kind_title(kind));
            assert_dialog(&format!("confirm_{kind}"), &app, &title);
            let full = render_to_buffer(&app);
            for (_, caps) in &tiers()[1..] {
                let (_, tiered) = render(*caps, index);
                let tiered = render_to_buffer(&tiered);
                assert_eq!(
                    styled_region(&tiered, popup_titled(&tiered, &title)),
                    styled_region(&full, popup_titled(&full, &title)),
                    "{kind}"
                );
            }
        }
    });
}

/// "archive_board" → "Archive Board": the confirmation's popup title.
fn kind_title(kind: &str) -> String {
    match kind {
        "cancel_edit" => "Discard Changes".into(),
        "merge_label" => "Merge Labels".into(),
        _ => kind
            .split('_')
            .map(|w| w[..1].to_uppercase() + &w[1..])
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// The real prompt over the description editor (the dialog sits on a live
/// insert there).
#[test]
fn confirm_cancel_edit_over_editor_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_demo_board(), TermCaps::full());
        keys(
            &mut app,
            &[
                KeyCode::Enter,
                KeyCode::Char('e'),
                KeyCode::Char('x'),
                KeyCode::Esc,
            ],
        );
        assert_eq!(app.mode, AppMode::Dialog);
        assert_dialog("confirm_cancel_edit_over_editor", &app, " Discard Changes ");
    });
}

#[test]
fn no_lists_styles() {
    with_temp_dir(|| {
        let meta = board_store::create_board("Empty".into()).unwrap();
        let mut app = app_on(&meta.id, TermCaps::full());
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.mode, AppMode::Dialog);
        assert_dialog("no_lists", &app, " Can't add a card ");
    });
}

// --- Card history ---

const HISTORY: &str = " History — Fix login flow ";

/// The demo card with three entries (newest first: description, labels,
/// title) above the "Created" row.
fn seed_history_board() -> BoardId {
    use crate::model::card::HistoryField;
    let id = seed_demo_board();
    let app = App::new(Some(id.clone())).unwrap();
    let mut card = app.board().unwrap().current_card().unwrap().clone();
    card.log_change(
        HistoryField::Title,
        "Edit title",
        Some("Fix login".into()),
        Some("Fix login flow".into()),
    );
    card.log_change(
        HistoryField::Labels,
        "Assign label 'bug'",
        None,
        Some("bug".into()),
    );
    card.log_change(
        HistoryField::Description,
        "Edit description",
        Some("Token expires.\n\n- check refresh".into()),
        Some("Token expires too early.\n\n- check refresh\n- add test".into()),
    );
    crate::storage::card_store::save_card(&id, &card).unwrap();
    id
}

#[test]
fn card_history_styles() {
    with_temp_dir(|| {
        let id = seed_history_board();
        let open = |caps| {
            let mut app = app_on(&id, caps);
            press(&mut app, KeyCode::Char('h'));
            assert_eq!(app.mode, AppMode::Dialog);
            app
        };
        assert_dialog_tiers("card_history_newest", HISTORY, open);
        let mut app = open(TermCaps::full());
        press(&mut app, KeyCode::Down);
        assert_dialog("card_history_middle", &app, HISTORY);
        press(&mut app, KeyCode::End);
        assert_dialog("card_history_created", &app, HISTORY);
        keys(&mut app, &[KeyCode::Home, KeyCode::Char('x')]);
        assert_dialog("card_history_delete_prompt", &app, HISTORY);
    });
}

#[test]
fn card_history_empty_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_demo_board(), TermCaps::full());
        press(&mut app, KeyCode::Char('h'));
        assert_dialog("card_history_empty", &app, HISTORY);
    });
}

/// The diff pane scrolled into a long description change.
#[test]
fn card_history_scrolled_styles() {
    with_temp_dir(|| {
        let mut app = app_on(&seed_demo_board(), TermCaps::full());
        set_long_history(&mut app);
        keys(&mut app, &[KeyCode::Char('h'), KeyCode::PageDown]);
        assert_dialog("card_history_scrolled", &app, HISTORY);
    });
}

// --- Export PDF ---

const EXPORT: &str = " Export PDF (mono) — Fix login flow ";

/// The export dialog on the demo card, browsing a temp folder as `./`
/// (nothing machine-specific is rendered): `..`, two folders, two PDFs (and
/// a text file it hides), plus `extra` more PDFs.
fn open_export(caps: TermCaps, extra: usize) -> (App, tempfile::TempDir) {
    use crate::dialog::export_pdf::ExportPdf;
    use crate::export::Theme;
    let tmp = tempfile::tempdir().unwrap();
    for dir in ["archive", "notes"] {
        std::fs::create_dir(tmp.path().join(dir)).unwrap();
    }
    let pdfs = ["report.pdf".to_string(), "summary.pdf".to_string()];
    let extra = (1..=extra).map(|i| format!("x{i:02}.pdf"));
    for name in pdfs.into_iter().chain(extra).chain(["todo.txt".into()]) {
        std::fs::write(tmp.path().join(name), "").unwrap();
    }
    let mut app = app_on(&seed_demo_board(), caps);
    let card_id = app.board().unwrap().current_card_id().unwrap().clone();
    app.open_dialog(Box::new(ExportPdf::new(
        card_id,
        "Fix login flow".into(),
        "English (default)".into(),
        Theme::Mono,
        tmp.path(),
        tmp.path().to_path_buf(),
    )));
    let typed = tmp.path().as_os_str().len() + 2;
    keys(&mut app, &vec![KeyCode::Backspace; typed]);
    type_text(&mut app, "./");
    (app, tmp)
}

#[test]
fn export_dialog_styles() {
    with_temp_dir(|| {
        for (suffix, caps) in tiers() {
            let (mut app, _tmp) = open_export(caps, 0);
            press(&mut app, KeyCode::Down);
            assert_dialog(&format!("export_parent_selected{suffix}"), &app, EXPORT);
        }
        let (mut app, _tmp) = open_export(TermCaps::full(), 0);
        // Focus in the input: no row selected, the file name as ghost text.
        assert_dialog("export_input", &app, EXPORT);
        keys(&mut app, &[KeyCode::Down; 3]);
        assert_dialog("export_folder_selected", &app, EXPORT);
        keys(&mut app, &[KeyCode::Down; 3]);
        assert_dialog("export_last_selected", &app, EXPORT);
        // Esc leaves the listing for the input.
        press(&mut app, KeyCode::Esc);
        assert_dialog("export_deselected", &app, EXPORT);
    });
}

#[test]
fn export_dialog_notice_styles() {
    with_temp_dir(|| {
        let (mut app, _tmp) = open_export(TermCaps::full(), 0);
        type_text(&mut app, "report.pdf");
        press(&mut app, KeyCode::Enter);
        assert_dialog("export_file_exists", &app, EXPORT);

        let (mut app, _tmp) = open_export(TermCaps::full(), 0);
        type_text(&mut app, "zzz");
        assert_dialog("export_nothing_here", &app, EXPORT);

        let (mut app, _tmp) = open_export(TermCaps::full(), 0);
        type_text(&mut app, "nope/");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.mode, AppMode::Dialog);
        assert_dialog("export_folder_missing", &app, EXPORT);
    });
}

/// A write that fails (a dangling symlink, even as root): the dialog stays as
/// typed, the failure toasts top-right.
#[cfg(unix)]
#[test]
fn export_dialog_failed_styles() {
    with_temp_dir(|| {
        let (mut app, tmp) = open_export(TermCaps::full(), 0);
        std::os::unix::fs::symlink("gone/broken.pdf", tmp.path().join("broken.pdf")).unwrap();
        type_text(&mut app, "broken.pdf");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.mode, AppMode::Dialog);
        insta::assert_snapshot!("export_failed", render_to_string(&app));
        assert_dialog("export_failed", &app, EXPORT);
    });
}

/// More entries than rows: the divider counts, the listing follows the
/// selection.
#[test]
fn export_dialog_scrolled_styles() {
    with_temp_dir(|| {
        let (mut app, _tmp) = open_export(TermCaps::full(), 8);
        keys(&mut app, &[KeyCode::Down; 13]);
        assert_dialog("export_scrolled", &app, EXPORT);
    });
}
