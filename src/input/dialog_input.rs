//! Dialog mode key dispatcher.
//!
//! Routes the event to the active `Box<dyn Dialog>` on `App` and
//! interprets its [`DialogOutcome`](crate::dialog::DialogOutcome) — applies
//! commands, side effects, status messages, and follow-up navigation.

use std::path::Path;

use anyhow::Context;
use crossterm::event::KeyEvent;

use crate::app::{App, AppMode};
use crate::board_directory;
use crate::command::Command;
use crate::dialog::{DialogSideEffect, Follow};
use crate::export::Theme;
use crate::insert::line_editor;
use crate::model::board::NewCardPosition;
use crate::model::id::CardId;
use crate::model::label::LabelColor;

pub fn handle(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    // Move the dialog out so it can be borrowed mutably alongside the board.
    let Some(mut dialog) = app.dialog.take() else {
        return Ok(());
    };
    let outcome = dialog.handle_key(key, app.board());
    // Back in place before the outcome runs: commands and side effects see
    // the dialog still open, and `follow` may replace or remove it.
    app.dialog = Some(dialog);

    let result = run_effects(app, outcome.apply, outcome.side_effect);
    if result.is_ok()
        && let Some(status) = outcome.status
    {
        app.set_status(status);
    }
    // The follow-up runs on failure too (ADR-0031): a dialog holds no typed
    // work, and it may have updated itself already (the archived lists drop
    // the row before the delete runs). The error's toast tells what failed.
    match outcome.follow {
        Follow::Stay => {}
        Follow::Close => app.close_dialog(),
        Follow::CloseTo(target) => app.close_dialog_to(target),
        // Mode stays `Dialog`.
        Follow::Open(next) => app.dialog = Some(next),
        // The dialog stays alive on `app.dialog`; Help-Esc returns to it.
        Follow::Help => app.mode = AppMode::Help,
    }
    result
}

/// The command, then the side effect — which is skipped if the command failed.
fn run_effects(
    app: &mut App,
    cmd: Option<Command>,
    effect: Option<DialogSideEffect>,
) -> anyhow::Result<()> {
    if let Some(cmd) = cmd {
        app.apply(cmd)?;
    }
    if let Some(effect) = effect {
        apply_side_effect(app, effect)?;
    }
    Ok(())
}

fn apply_side_effect(app: &mut App, effect: DialogSideEffect) -> anyhow::Result<()> {
    match effect {
        DialogSideEffect::SetLabelFilter { label_id } => {
            if let Some(editor) = &mut app.editor {
                editor.set_label_filter(label_id);
            }
        }
        DialogSideEffect::DeleteArchivedBoard { board_id, name } => {
            board_directory::delete(&board_id)
                .with_context(|| format!("Could not delete board '{name}'"))?;
            app.set_status(format!("Deleted board '{name}'"));
        }
        DialogSideEffect::DeleteArchivedList {
            list_id,
            name,
            card_ids,
        } => {
            let Some(editor) = &mut app.editor else {
                return Ok(());
            };
            // On failure the list stays archived with the cards that could
            // not be deleted.
            editor
                .delete_archived_list(&list_id, &card_ids)
                .with_context(|| format!("Could not delete list '{name}'"))?;
            app.set_status(format!("Deleted list '{name}'"));
        }
        DialogSideEffect::ExportCardPdf {
            card_id,
            path,
            theme,
        } => export_card_pdf(app, &card_id, &path, theme),
        DialogSideEffect::DeleteArchivedCard { card_id, title } => {
            let Some(editor) = &mut app.editor else {
                return Ok(());
            };
            editor
                .delete_archived_card(&card_id)
                .with_context(|| format!("Could not delete card '{title}'"))?;
            app.set_status(format!("Deleted card '{title}'"));
        }
        DialogSideEffect::RestoreArchivedBoard { board_id } => {
            board_directory::restore(&board_id).context("Could not restore board")?;
            app.reload_boards()?;
        }
        DialogSideEffect::ArchiveSelectedBoard => archive_selected_board(app)?,
        DialogSideEffect::ConfigureSelectedBoard {
            color,
            new_card_position,
        } => configure_selected_board(app, color, new_card_position)?,
        DialogSideEffect::StageAndRestoreCard { card } => {
            let card_id = card.id.clone();
            if let Some(editor) = &mut app.editor {
                editor.with_extra_card(card);
            }
            app.apply(Command::RestoreCard { card_id })?;
        }
        DialogSideEffect::DiscardDescriptionEdit => {
            app.insert = None;
            app.dialog = None;
            app.mode = app.take_return_mode();
        }
        DialogSideEffect::ResumeDescriptionEdit => {
            // The MarkdownEditor handler is still on `app.insert`.
            app.dialog = None;
            app.mode = AppMode::Insert;
        }
        DialogSideEffect::ReorderLabels { from, to } => {
            app.apply(Command::ReorderLabels { from, to })?;
        }
        DialogSideEffect::StartNewLabelInsert { from_picker } => {
            // The insert's confirm reopens the LabelManager.
            app.dialog = None;
            app.start_insert(Box::new(line_editor::NewLabelName::new(from_picker)));
        }
        DialogSideEffect::StartNewListInsert => {
            app.dialog = None;
            app.start_insert(Box::new(line_editor::NewListName::new()));
        }
        DialogSideEffect::StartRenameLabelInsert {
            label_idx,
            current_name,
            from_picker,
        } => {
            let label_id = app
                .board()
                .and_then(|b| b.meta.labels.get(label_idx))
                .map(|l| l.id.clone());
            if let Some(label_id) = label_id {
                app.dialog = None;
                app.start_insert(Box::new(line_editor::EditLabelName::new(
                    label_id,
                    label_idx,
                    &current_name,
                    from_picker,
                )));
            }
        }
    }
    Ok(())
}

/// Export failures are shown as a toast; they are not worth crashing the TUI for.
fn export_card_pdf(app: &mut App, card_id: &CardId, path: &Path, theme: Theme) {
    let Some(board) = app.board() else { return };
    let Some(card) = board.cards.get(card_id) else {
        return;
    };
    let list = board
        .lists
        .iter()
        .find(|l| l.id == card.list_id)
        .map_or("", |l| l.name.as_str());
    let written = crate::export::card_pdf(&board.meta, list, card, theme)
        .and_then(|pdf| std::fs::write(path, pdf).map_err(Into::into));
    match written {
        Ok(()) => {
            app.export_dir = path.parent().map(Path::to_path_buf);
            app.set_status(format!("Exported PDF to {}", path.display()));
        }
        Err(e) => app.set_status(format!("Export failed: {e}")),
    }
}

fn archive_selected_board(app: &mut App) -> anyhow::Result<()> {
    let Some(id) = app.selected_board().map(|b| b.id.clone()) else {
        return Ok(());
    };
    board_directory::archive(&id).context("Could not archive board")?;
    app.reload_boards()?;
    // Keep the cursor in range, also when no board is left.
    app.selected_board_idx = app
        .selected_board_idx
        .min(app.boards.len().saturating_sub(1));
    Ok(())
}

fn configure_selected_board(
    app: &mut App,
    color: LabelColor,
    new_card_position: NewCardPosition,
) -> anyhow::Result<()> {
    let Some(id) = app.selected_board().map(|b| b.id.clone()) else {
        return Ok(());
    };
    board_directory::configure_board(&id, color, new_card_position)
        .context("Could not configure board")?;
    if let Some(board) = app.selected_board_mut() {
        board.accent_color = color;
        board.new_card_position = new_card_position;
    }
    // The open board keeps its own copy of the settings.
    if let Some(editor) = &mut app.editor
        && editor.board().meta.id == id
    {
        editor.reload()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::{App, AppMode};
    use crate::input::handle_input;
    use crate::model::card::Card;
    use crate::storage::board_store;
    use crate::test_support::with_temp_dir;

    fn press(app: &mut App, code: KeyCode) {
        handle_input(app, KeyEvent::new(code, KeyModifiers::empty())).unwrap();
    }

    fn app_with_card(title: &str) -> App {
        let mut meta = board_store::create_board("Test".into()).unwrap();
        let list = crate::test_support::add_list(&mut meta, "To Do");
        let mut card = Card::new(title.into());
        crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));
        App::new(Some(meta.id)).unwrap()
    }

    /// The board's only list archived, then `V` (archived lists) and `x`.
    fn delete_archived_list(app: &mut App) {
        let list_id = app.board().unwrap().lists[0].id.clone();
        app.apply(crate::command::Command::ArchiveList { list_id })
            .unwrap();
        press(app, KeyCode::Char('V'));
        assert_eq!(app.mode, AppMode::Dialog);
        press(app, KeyCode::Char('x'));
    }

    fn status(app: &App) -> &str {
        &app.status_message.as_ref().unwrap().0
    }

    #[test]
    fn x_on_an_archived_list_deletes_it_and_says_so() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            delete_archived_list(&mut app);
            assert_eq!(status(&app), "Deleted list 'To Do'");
            assert!(app.editor.as_ref().unwrap().archived_lists().is_empty());
        });
    }

    #[test]
    fn a_failed_archived_list_delete_toasts_instead_of_quitting() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            let board = app.board().unwrap();
            let card_path = crate::storage::paths::card_path(
                &board.meta.id,
                board.cards.keys().next().unwrap(),
            );
            // A directory in the card file's place cannot be removed as a file.
            std::fs::remove_file(&card_path).unwrap();
            std::fs::create_dir(&card_path).unwrap();

            delete_archived_list(&mut app);
            assert!(
                status(&app).starts_with("Could not delete list 'To Do': "),
                "{}",
                status(&app)
            );
            assert_eq!(app.editor.as_ref().unwrap().archived_lists().len(), 1);
        });
    }

    /// The card archived, then `v` (archived cards) and `x`.
    fn delete_archived_card(app: &mut App) {
        let card_id = app.board().unwrap().current_card_id().unwrap().clone();
        app.apply(crate::command::Command::ArchiveCard { card_id })
            .unwrap();
        press(app, KeyCode::Char('v'));
        assert_eq!(app.mode, AppMode::Dialog);
        press(app, KeyCode::Char('x'));
    }

    fn card_path(app: &App) -> std::path::PathBuf {
        let board = app.board().unwrap();
        crate::storage::paths::card_path(&board.meta.id, board.cards.keys().next().unwrap())
    }

    #[test]
    fn x_on_an_archived_card_deletes_it_and_says_so() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            let path = card_path(&app);
            delete_archived_card(&mut app);
            assert_eq!(status(&app), "Deleted card 'Card'");
            assert!(!path.exists());
        });
    }

    #[test]
    fn a_failed_archived_card_delete_toasts_instead_of_quitting() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            let card_id = app.board().unwrap().current_card_id().unwrap().clone();
            app.apply(crate::command::Command::ArchiveCard { card_id })
                .unwrap();
            press(&mut app, KeyCode::Char('v'));
            // A directory in the card file's place cannot be removed as a file.
            let path = card_path(&app);
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
            press(&mut app, KeyCode::Char('x'));
            assert!(
                status(&app).starts_with("Could not delete card 'Card': "),
                "{}",
                status(&app)
            );
        });
    }

    /// An archived board, its delete confirmation open in the board selector.
    fn confirm_deleting_archived_board() -> (App, std::path::PathBuf) {
        let meta = board_store::create_board("Old".into()).unwrap();
        crate::board_directory::archive(&meta.id).unwrap();
        let mut app = App::new(None).unwrap();
        assert_eq!(app.mode, AppMode::BoardSelector);
        press(&mut app, KeyCode::Char('v'));
        press(&mut app, KeyCode::Char('x'));
        (app, crate::storage::paths::board_dir(&meta.id))
    }

    #[test]
    fn deleting_an_archived_board_says_so() {
        with_temp_dir(|| {
            let (mut app, dir) = confirm_deleting_archived_board();
            press(&mut app, KeyCode::Char('y'));
            assert_eq!(status(&app), "Deleted board 'Old'");
            assert!(!dir.exists());
        });
    }

    #[test]
    fn a_failed_archived_board_delete_toasts_instead_of_quitting() {
        with_temp_dir(|| {
            let (mut app, dir) = confirm_deleting_archived_board();
            // A file in the board directory's place: removing it as a
            // directory fails, even as root.
            std::fs::remove_dir_all(&dir).unwrap();
            std::fs::write(&dir, "").unwrap();
            press(&mut app, KeyCode::Char('y'));
            assert!(
                status(&app).starts_with("Could not delete board 'Old': "),
                "{}",
                status(&app)
            );
        });
    }

    #[test]
    fn p_exports_the_card_and_the_next_export_starts_in_the_same_folder() {
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            let mut app = app_with_card("First card");
            app.export_dir = Some(out.path().to_path_buf());

            press(&mut app, KeyCode::Char('p'));
            assert_eq!(app.mode, AppMode::Dialog);
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::Normal);

            let file = out.path().join("first-card.pdf");
            assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF-"));
            assert_eq!(app.export_dir.as_deref(), Some(out.path()));
            let status = &app.status_message.as_ref().unwrap().0;
            assert!(status.starts_with("Exported PDF to "), "{status}");
        });
    }

    fn dialog_title(app: &App) -> String {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|frame| crate::ui::render(frame, app))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    fn shift(app: &mut App, c: char) {
        handle_input(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT)).unwrap();
    }

    #[test]
    fn p_is_monochrome_and_capital_p_is_color_in_both_board_view_and_card_detail() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            for in_detail in [false, true] {
                if in_detail {
                    press(&mut app, KeyCode::Enter);
                    assert_eq!(app.mode, AppMode::CardDetail);
                }
                press(&mut app, KeyCode::Char('p'));
                assert!(dialog_title(&app).contains("Export PDF (mono)"));
                press(&mut app, KeyCode::Esc);
                assert_ne!(app.mode, AppMode::Dialog);

                shift(&mut app, 'P');
                assert_eq!(app.mode, AppMode::Dialog);
                assert!(dialog_title(&app).contains("Export PDF (color)"));
                press(&mut app, KeyCode::Esc);
            }
        });
    }

    #[test]
    fn both_styles_get_the_same_default_file_name() {
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            let mut app = app_with_card("Same name");
            app.export_dir = Some(out.path().to_path_buf());
            press(&mut app, KeyCode::Char('p'));
            press(&mut app, KeyCode::Enter);
            let file = out.path().join("same-name.pdf");
            let mono = std::fs::read(&file).unwrap();

            shift(&mut app, 'P');
            press(&mut app, KeyCode::Enter);
            assert_eq!(
                app.mode,
                AppMode::Dialog,
                "the existing file asks before overwriting"
            );
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::Normal);
            assert_ne!(
                std::fs::read(&file).unwrap(),
                mono,
                "overwritten with the color export"
            );
            let names: Vec<_> = std::fs::read_dir(out.path()).unwrap().flatten().collect();
            assert_eq!(names.len(), 1, "no second file");
        });
    }

    fn web_app(title: &str) -> (App, crate::export::web::tests::SharedBuf) {
        let sink = crate::export::web::tests::SharedBuf::default();
        let mut app = app_with_card(title);
        app.web_sink = Some(Box::new(sink.clone()));
        (app, sink)
    }

    #[test]
    fn in_a_browser_session_p_sends_the_pdf_to_the_page_without_a_dialog() {
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            let (mut app, sink) = web_app("Web card");
            app.export_dir = Some(out.path().to_path_buf());

            press(&mut app, KeyCode::Char('p'));
            assert_eq!(app.mode, AppMode::Normal, "no save dialog in the browser");
            let parts = crate::export::web::tests::parse(&sink.0.borrow());
            assert!(!parts.is_empty());
            assert!(
                parts
                    .iter()
                    .all(|(_, total, name, _)| *total == parts.len() && name == "web-card.pdf")
            );
            let pdf: Vec<u8> = parts.into_iter().flat_map(|p| p.3).collect();
            assert!(pdf.starts_with(b"%PDF-"));
            assert_eq!(
                app.status_message.as_ref().unwrap().0,
                "Sent web-card.pdf to your browser"
            );
            assert_eq!(
                std::fs::read_dir(out.path()).unwrap().count(),
                0,
                "nothing is written on the server"
            );
        });
    }

    #[test]
    fn capital_p_sends_the_color_version_and_card_detail_works_too() {
        with_temp_dir(|| {
            let (mut app, sink) = web_app("Web card");
            press(&mut app, KeyCode::Char('p'));
            let mono: Vec<u8> = crate::export::web::tests::parse(&sink.0.borrow())
                .into_iter()
                .flat_map(|p| p.3)
                .collect();
            sink.0.borrow_mut().clear();

            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::CardDetail);
            shift(&mut app, 'P');
            assert_eq!(app.mode, AppMode::CardDetail);
            let color: Vec<u8> = crate::export::web::tests::parse(&sink.0.borrow())
                .into_iter()
                .flat_map(|p| p.3)
                .collect();
            assert!(color.starts_with(b"%PDF-"));
            assert_ne!(color, mono);
        });
    }

    #[test]
    fn a_failing_browser_export_toasts_instead_of_crashing() {
        struct Broken;
        impl std::io::Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("pipe closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            app.web_sink = Some(Box::new(Broken));
            press(&mut app, KeyCode::Char('p'));
            assert_eq!(app.mode, AppMode::Normal);
            assert!(
                app.status_message
                    .as_ref()
                    .unwrap()
                    .0
                    .starts_with("Export failed:")
            );
        });
    }

    #[test]
    fn export_dialog_opens_from_card_detail_too() {
        with_temp_dir(|| {
            let mut app = app_with_card("Card");
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::CardDetail);
            press(&mut app, KeyCode::Char('p'));
            assert_eq!(app.mode, AppMode::Dialog);
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.mode, AppMode::CardDetail);
        });
    }

    #[test]
    fn export_into_a_vanished_folder_keeps_the_dialog_open() {
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            let mut app = app_with_card("Card");
            app.export_dir = Some(out.path().to_path_buf());
            press(&mut app, KeyCode::Char('p'));
            std::fs::remove_dir_all(out.path()).unwrap();
            press(&mut app, KeyCode::Char('x'));
            press(&mut app, KeyCode::Enter);
            assert_eq!(
                app.mode,
                AppMode::Dialog,
                "folder check keeps the dialog open"
            );
        });
    }
}
