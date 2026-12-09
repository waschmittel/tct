//! Dialog mode key dispatcher.
//!
//! Routes the event to the active `Box<dyn Dialog>` on `App` and
//! interprets its [`DialogOutcome`](crate::dialog::DialogOutcome): runs the
//! command and side effect, toasts what they report, then follows up — a
//! listing as the state is after the effect (ADR-0033).

use std::path::Path;

use anyhow::Context;
use crossterm::event::KeyEvent;

use super::report;
use crate::app::{App, AppMode};
use crate::board_directory;
use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::dialog::archived_boards::ArchivedBoards;
use crate::dialog::archived_cards::ArchivedCards;
use crate::dialog::archived_lists::ArchivedLists;
use crate::dialog::label_manager::LabelManager;
use crate::dialog::{DialogSideEffect, Follow, Listing};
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
    let holds_input = dialog.holds_input();
    // Back in place before the outcome runs: commands and side effects see
    // the dialog still open, and `follow` may replace or remove it.
    app.dialog = Some(dialog);

    let result = run_effects(app, outcome.apply, outcome.side_effect);
    // A failed effect keeps typed input to correct and retry. Other dialogs
    // follow either way (ADR-0031): they hold no typed work, and a listing is
    // read only now, so it shows what the effect left.
    if result.is_err() && holds_input {
        return result;
    }
    let followed = follow(app, outcome.follow);
    result.and(followed)
}

/// The command, then the side effect — which is skipped if the command
/// failed. Each toasts its own report once it landed.
fn run_effects(
    app: &mut App,
    cmd: Option<Command>,
    effect: Option<DialogSideEffect>,
) -> anyhow::Result<()> {
    if let Some(cmd) = cmd {
        report::apply(app, cmd)?;
    }
    if let Some(effect) = effect
        && let Some(report) = apply_side_effect(app, effect)?
    {
        app.set_status(report);
    }
    Ok(())
}

fn follow(app: &mut App, follow: Follow) -> anyhow::Result<()> {
    match follow {
        Follow::Stay => {}
        Follow::Close => app.close_dialog(),
        Follow::CloseTo(target) => app.close_dialog_to(target),
        // Mode stays `Dialog`.
        Follow::Open(next) => app.dialog = Some(next),
        Follow::Listing(listing) => open_listing(app, listing)?,
        // The dialog stays alive on `app.dialog`; Help-Esc returns to it.
        Follow::Help => app.mode = AppMode::Help,
    }
    Ok(())
}

/// Opens `listing` with its content read now. The board's own listings come
/// from the Board Editor, which is as the disk has it (ADR-0031); archived
/// boards are not loaded, so they are read from disk — if that fails, the
/// listing closes as if empty.
fn open_listing(app: &mut App, listing: Listing) -> anyhow::Result<()> {
    let next = match listing {
        Listing::ArchivedBoards { selected } => {
            match board_directory::list_archived().context("Could not list archived boards") {
                Ok(boards) => ArchivedBoards::reopen_or_close(boards, selected),
                Err(e) => {
                    app.close_dialog_to(AppMode::BoardSelector);
                    return Err(e);
                }
            }
        }
        Listing::ArchivedLists { selected } => {
            let lists = app
                .editor
                .as_ref()
                .map(BoardEditor::archived_lists)
                .unwrap_or_default();
            ArchivedLists::reopen_or_close(lists, selected)
        }
        Listing::ArchivedCards { selected } => {
            let cards = app
                .board()
                .map(|b| b.archived_cards().into_iter().cloned().collect())
                .unwrap_or_default();
            ArchivedCards::reopen_or_close(cards, selected)
        }
        Listing::Labels {
            select,
            row,
            from_picker,
        } => {
            let labels = app.board().map_or(&[][..], |b| b.meta.labels.as_slice());
            let manager = LabelManager::selecting(labels, &select, row, from_picker);
            Follow::Open(Box::new(manager))
        }
    };
    follow(app, next)
}

/// Runs `effect`; the result is the toast for what it did, if anything. The
/// targets are looked up here, in the current state, so that the toast and
/// a failure's context can name them.
fn apply_side_effect(app: &mut App, effect: DialogSideEffect) -> anyhow::Result<Option<String>> {
    let report = match effect {
        DialogSideEffect::SetLabelFilter { label_id } => {
            if let Some(editor) = &mut app.editor {
                editor.set_label_filter(label_id);
            }
            None
        }
        DialogSideEffect::DeleteArchivedBoard { board_id } => {
            let name = board_directory::load(&board_id)
                .context("Could not delete board")?
                .name;
            board_directory::delete(&board_id)
                .with_context(|| format!("Could not delete board '{name}'"))?;
            Some(format!("Deleted board '{name}'"))
        }
        DialogSideEffect::DeleteArchivedList { list_id } => {
            let editor = open_editor(app)?;
            let name = editor
                .archived_lists()
                .into_iter()
                .find(|l| l.id == list_id)
                .map(|l| l.name)
                .context("Could not delete list: it is not archived")?;
            // On failure the list stays archived with the cards that could
            // not be deleted.
            editor
                .delete_archived_list(&list_id)
                .with_context(|| format!("Could not delete list '{name}'"))?;
            Some(format!("Deleted list '{name}'"))
        }
        DialogSideEffect::ExportCardPdf {
            card_id,
            path,
            theme,
        } => export_card_pdf(app, &card_id, &path, theme)?,
        DialogSideEffect::DeleteArchivedCard { card_id } => {
            let editor = open_editor(app)?;
            let title = editor
                .board()
                .cards
                .get(&card_id)
                .filter(|c| c.archived)
                .map(|c| c.title.clone())
                .context("Could not delete card: it is not archived")?;
            editor
                .delete_archived_card(&card_id)
                .with_context(|| format!("Could not delete card '{title}'"))?;
            Some(format!("Deleted card '{title}'"))
        }
        DialogSideEffect::RestoreArchivedBoard { board_id } => {
            let name = board_directory::restore(&board_id).context("Could not restore board")?;
            app.reload_boards()?;
            Some(format!("Restored board '{name}'"))
        }
        DialogSideEffect::ArchiveSelectedBoard => archive_selected_board(app)?,
        DialogSideEffect::ConfigureSelectedBoard {
            color,
            new_card_position,
        } => configure_selected_board(app, color, new_card_position)?,
        DialogSideEffect::DiscardDescriptionEdit => {
            app.insert = None;
            app.dialog = None;
            app.mode = app.take_return_mode();
            None
        }
        DialogSideEffect::ResumeDescriptionEdit => {
            // The MarkdownEditor handler is still on `app.insert`.
            app.dialog = None;
            app.mode = AppMode::Insert;
            None
        }
        DialogSideEffect::StartNewLabelInsert { from_picker } => {
            // The insert's confirm reopens the LabelManager.
            app.dialog = None;
            app.start_insert(Box::new(line_editor::NewLabelName::new(from_picker)));
            None
        }
        DialogSideEffect::StartNewListInsert => {
            app.dialog = None;
            app.start_insert(Box::new(line_editor::NewListName::new()));
            None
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
            None
        }
    };
    Ok(report)
}

fn open_editor(app: &mut App) -> anyhow::Result<&mut BoardEditor> {
    app.editor
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("no board loaded"))
}

fn export_card_pdf(
    app: &mut App,
    card_id: &CardId,
    path: &Path,
    theme: Theme,
) -> anyhow::Result<Option<String>> {
    let Some(board) = app.board() else {
        return Ok(None);
    };
    let Some(card) = board.cards.get(card_id) else {
        return Ok(None);
    };
    let list = board
        .lists
        .iter()
        .find(|l| l.id == card.list_id)
        .map_or("", |l| l.name.as_str());
    let pdf = crate::export::card_pdf(&board.meta, list, card, theme).context("Export failed")?;
    std::fs::write(path, pdf).context("Export failed")?;
    app.export_dir = path.parent().map(Path::to_path_buf);
    Ok(Some(format!("Exported PDF to {}", path.display())))
}

fn archive_selected_board(app: &mut App) -> anyhow::Result<Option<String>> {
    let Some(id) = app.selected_board().map(|b| b.id.clone()) else {
        return Ok(None);
    };
    let name = board_directory::archive(&id).context("Could not archive board")?;
    app.reload_boards()?;
    // Keep the cursor in range, also when no board is left.
    app.selected_board_idx = app
        .selected_board_idx
        .min(app.boards.len().saturating_sub(1));
    Ok(Some(format!("Archived board '{name}'")))
}

fn configure_selected_board(
    app: &mut App,
    color: LabelColor,
    new_card_position: NewCardPosition,
) -> anyhow::Result<Option<String>> {
    let Some(id) = app.selected_board().map(|b| b.id.clone()) else {
        return Ok(None);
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
    Ok(Some("Board configuration saved".into()))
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

    /// The open dialog alone (no toast) and the cursor: its whole state on
    /// screen — typed path, caret, listing, selection, notice.
    fn dialog_view(app: &App) -> (String, ratatui::layout::Position) {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        let dialog = app.dialog.as_ref().expect("dialog open");
        terminal
            .draw(|f| dialog.render(f, f.area(), app.board(), app.accent_color()))
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        (text, terminal.get_cursor_position().unwrap())
    }

    fn type_text(app: &mut App, text: &str) {
        text.chars().for_each(|c| press(app, KeyCode::Char(c)));
    }

    /// Writes that pass the dialog's checks and fail (even as root): the
    /// dialog stays as typed with the failure toasted; a retry lands.
    #[cfg(unix)]
    #[test]
    fn a_failed_export_keeps_the_dialog_as_typed_and_a_retry_lands() {
        use std::os::unix::fs::symlink;
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            // Its target's folder is missing / it resolves to itself.
            symlink(
                out.path().join("gone/x.pdf"),
                out.path().join("dangling.pdf"),
            )
            .unwrap();
            symlink("loop.pdf", out.path().join("loop.pdf")).unwrap();
            for name in ["dangling.pdf", "loop.pdf"] {
                let mut app = app_with_card("Card");
                app.export_dir = Some(out.path().to_path_buf());
                press(&mut app, KeyCode::Char('p'));
                app.export_dir = None;
                type_text(&mut app, name);
                press(&mut app, KeyCode::Left);
                press(&mut app, KeyCode::Left);
                let before = dialog_view(&app);

                press(&mut app, KeyCode::Enter);
                assert_eq!(app.mode, AppMode::Dialog, "{name}");
                let status = &app.status_message.as_ref().unwrap().0;
                assert!(status.starts_with("Export failed: "), "{name}: {status}");
                assert_eq!(dialog_view(&app), before, "{name}: state kept");
                assert_eq!(app.export_dir, None, "only a landed export is remembered");

                press(&mut app, KeyCode::End);
                name.chars()
                    .for_each(|_| press(&mut app, KeyCode::Backspace));
                type_text(&mut app, "good");
                press(&mut app, KeyCode::Enter);
                assert_eq!(app.mode, AppMode::Normal, "{name}");
                let file = out.path().join("good.pdf");
                assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF-"));
                assert_eq!(app.export_dir.as_deref(), Some(out.path()));
                let status = &app.status_message.as_ref().unwrap().0;
                assert!(status.starts_with("Exported PDF to "), "{status}");
                std::fs::remove_file(file).unwrap();
            }
        });
    }

    /// Disk full, on an existing file: the confirmed overwrite fails, the
    /// dialog stays, and the next Enter asks again before writing.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_keeps_the_dialog_and_asks_again_before_overwriting() {
        const ASK: &str = "Enter again to overwrite";
        with_temp_dir(|| {
            let out = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink("/dev/full", out.path().join("full.pdf")).unwrap();
            let mut app = app_with_card("Card");
            app.export_dir = Some(out.path().to_path_buf());
            press(&mut app, KeyCode::Char('p'));
            type_text(&mut app, "full.pdf");
            press(&mut app, KeyCode::Enter);
            assert!(dialog_view(&app).0.contains(ASK));
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::Dialog);
            let status = &app.status_message.as_ref().unwrap().0;
            assert!(status.starts_with("Export failed: "), "{status}");
            assert!(!dialog_view(&app).0.contains(ASK));
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::Dialog);
            assert!(dialog_view(&app).0.contains(ASK));
        });
    }
}
