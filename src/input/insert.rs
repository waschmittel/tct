//! Insert mode key dispatcher.
//!
//! Routes the event to the active `Box<dyn InsertHandler>` on `App` and
//! interprets its [`InsertOutcome`] — applies commands, side effects,
//! and follow-up navigation.

use anyhow::Context;
use crossterm::event::KeyEvent;

use crate::app::{App, AppMode};
use crate::board_directory;
use crate::command::Command;
use crate::insert::{InsertOutcome, InsertSideEffect};
use crate::model::id::CardId;

pub fn handle_paste(app: &mut App, text: &str) -> anyhow::Result<()> {
    let Some(mut handler) = app.insert.take() else {
        return Ok(());
    };
    handler.handle_paste(text);
    app.insert = Some(handler);
    Ok(())
}

pub fn handle(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    // Move the handler out so it can be borrowed mutably alongside the board.
    let Some(mut handler) = app.insert.take() else {
        return Ok(());
    };
    let outcome = handler.handle_key(key, app.board());
    app.insert = Some(handler);

    // A failing command or side effect returns before the handler closes,
    // so a failed confirm keeps its input (ADR-0031).
    match outcome {
        InsertOutcome::Stay => {}
        InsertOutcome::StayWithStatus(Some(msg)) => app.set_status(msg),
        InsertOutcome::StayWithStatus(None) => app.status_message = None,
        InsertOutcome::Cancel => app.cancel_insert(),
        InsertOutcome::Save(cmd) => {
            apply_and_report(app, cmd)?;
            if let Some(handler) = &mut app.insert {
                handler.saved();
            }
        }
        InsertOutcome::Confirm(cmd) => {
            // Selection-follow for Add* commands happens inside
            // BoardEditor::apply.
            apply_and_report(app, cmd)?;
            app.cancel_insert();
        }
        InsertOutcome::ConfirmAndOpenDialog(cmd, dialog) => {
            apply_and_report(app, cmd)?;
            app.insert = None;
            app.open_dialog(dialog);
        }
        InsertOutcome::OpenDialog(dialog) => {
            app.insert = None;
            app.open_dialog(dialog);
        }
        InsertOutcome::OpenDialogOverInsert(dialog) => app.open_dialog_over_insert(dialog),
        InsertOutcome::ConfirmSideEffect(effect) => apply_side_effect(app, *effect)?,
        // The handler stays alive on `app.insert`; Help-Esc returns to it.
        InsertOutcome::Help => app.mode = AppMode::Help,
    }
    Ok(())
}

/// Applies an insert's command and toasts what it did.
fn apply_and_report(app: &mut App, cmd: Command) -> anyhow::Result<()> {
    let status = status_for(app, &cmd);
    app.apply(cmd)?;
    if let Some(status) = status {
        app.set_status(status);
    }
    Ok(())
}

/// The toast for a command an insert handler confirmed; `None` for commands
/// without one.
fn status_for(app: &App, cmd: &Command) -> Option<String> {
    let status = match cmd {
        Command::AddCard { title, .. } => format!("Added card '{title}'"),
        Command::EditCardTitle { title, .. } => format!("Renamed card to '{title}'"),
        Command::EditCardDescription { card_id, .. } => {
            format!("Saved description of '{}'", card_title(app, card_id))
        }
        Command::SetDueDate { card_id, date } => {
            format!("Due date of '{}' set to {date}", card_title(app, card_id))
        }
        Command::ClearDueDate { card_id } => {
            format!("Cleared due date of '{}'", card_title(app, card_id))
        }
        Command::AddChecklistItem { text, .. } => format!("Added item '{text}'"),
        Command::EditChecklistItem { text, .. } => format!("Saved item '{text}'"),
        Command::AddList { name } => format!("Added list '{name}'"),
        Command::RenameList { name, .. } => format!("Renamed list to '{name}'"),
        Command::DefineLabel { name, .. } => format!("Created label '{name}'"),
        _ => return None,
    };
    Some(status)
}

/// Title of a card on the loaded board, for status messages.
fn card_title(app: &App, card_id: &CardId) -> String {
    app.board()
        .and_then(|b| b.cards.get(card_id))
        .map_or_else(|| "card".into(), |c| c.title.clone())
}

/// Runs the effect and closes the insert once it is on disk — before the
/// follow-up re-listing, so a failing re-list cannot invite a second create.
fn apply_side_effect(app: &mut App, effect: InsertSideEffect) -> anyhow::Result<()> {
    match effect {
        InsertSideEffect::CreateBoard { name } => {
            let meta = board_directory::create(name).context("Could not create board")?;
            app.cancel_insert();
            app.set_status(format!("Created board '{}'", meta.name));
            app.reload_boards()?;
        }
        InsertSideEffect::RenameSelectedBoard { new_name } => {
            if let Some(board) = app.selected_board_mut() {
                board.name = board_directory::rename(&board.id, new_name)
                    .context("Could not rename board")?;
                let status = format!("Renamed board to '{}'", board.name);
                app.set_status(status);
            }
            app.cancel_insert();
        }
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

    /// App parked in the description editor for the only card, with the
    /// editor's buffer already modified (so Esc triggers the discard prompt).
    fn app_editing_description() -> App {
        let mut meta = board_store::create_board("Test".into()).unwrap();
        let list = crate::test_support::add_list(&mut meta, "To Do");
        let mut card = Card::new("Card".into());
        crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));

        let mut app = App::new(Some(meta.id)).unwrap();
        app.mode = AppMode::CardDetail;
        // Open the description editor and modify it.
        press(&mut app, KeyCode::Char('e'));
        assert!(matches!(app.mode, AppMode::Insert));
        press(&mut app, KeyCode::Char('x'));
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        handle_input(app, KeyEvent::new(code, KeyModifiers::empty())).unwrap();
    }

    fn is_markdown_editor(app: &App) -> bool {
        app.insert
            .as_ref()
            .and_then(|h| {
                h.as_any()
                    .downcast_ref::<crate::insert::markdown_editor::MarkdownEditor>()
            })
            .is_some()
    }

    #[test]
    fn esc_with_unsaved_changes_opens_dialog_and_keeps_editor_alive() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            press(&mut app, KeyCode::Esc);
            // Dialog is shown, but the editor handler must stay alive so a
            // resume can return to it.
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(app.dialog.is_some());
            assert!(is_markdown_editor(&app), "editor handler dropped");
        });
    }

    #[test]
    fn resume_returns_to_a_live_editor_not_a_frozen_insert_mode() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            press(&mut app, KeyCode::Esc);
            // "n" = keep editing.
            press(&mut app, KeyCode::Char('n'));
            assert!(matches!(app.mode, AppMode::Insert));
            assert!(
                is_markdown_editor(&app),
                "resumed Insert mode has no handler"
            );
            // Regression guard: a key must still be handled (not frozen).
            press(&mut app, KeyCode::Char('z'));
            assert!(matches!(app.mode, AppMode::Insert));
            assert!(is_markdown_editor(&app));
        });
    }

    #[test]
    fn discard_returns_to_card_detail_not_a_frozen_insert_mode() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            press(&mut app, KeyCode::Esc);
            // "y" = discard changes.
            press(&mut app, KeyCode::Char('y'));
            assert!(
                matches!(app.mode, AppMode::CardDetail),
                "discard should return to CardDetail, got {:?}",
                app.mode
            );
            assert!(app.insert.is_none(), "editor handler should be gone");
            assert!(app.dialog.is_none());
            // Regression guard: card detail still responds.
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, AppMode::Normal));
        });
    }

    #[test]
    fn ctrl_s_saves_description_without_closing_editor() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            handle_input(
                &mut app,
                KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
            )
            .unwrap();

            // Editor remains open in Insert mode
            assert!(matches!(app.mode, AppMode::Insert));
            assert!(is_markdown_editor(&app));

            // Card description on the board was updated
            let card_id = app.board().unwrap().current_card().unwrap().id.clone();
            assert_eq!(app.board().unwrap().cards[&card_id].description, "x");

            // Since changes were saved, Esc should exit directly without discard prompt
            press(&mut app, KeyCode::Esc);
            assert!(matches!(app.mode, AppMode::CardDetail));
            assert!(app.insert.is_none());
            assert!(app.dialog.is_none());
        });
    }

    #[test]
    fn ctrl_q_saves_description_and_closes_editor() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            handle_input(
                &mut app,
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL),
            )
            .unwrap();

            // Closes editor and returns to CardDetail
            assert!(matches!(app.mode, AppMode::CardDetail));
            assert!(app.insert.is_none());

            // Card description on the board was updated
            let card_id = app.board().unwrap().current_card().unwrap().id.clone();
            assert_eq!(app.board().unwrap().cards[&card_id].description, "x");
        });
    }

    fn ctrl(app: &mut App, c: char) {
        handle_input(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)).unwrap();
    }

    fn cursor(app: &App) -> (usize, usize) {
        app.insert
            .as_ref()
            .and_then(|h| {
                h.as_any()
                    .downcast_ref::<crate::insert::markdown_editor::MarkdownEditor>()
            })
            .unwrap()
            .input
            .textarea
            .cursor()
    }

    /// Editor open on a card with a 3-line description, cursor moved to (1, 2).
    fn app_with_moved_cursor() -> App {
        let mut app = app_editing_description();
        for line in ["a", "bcd", "e"] {
            press(&mut app, KeyCode::Enter);
            for c in line.chars() {
                press(&mut app, KeyCode::Char(c));
            }
        }
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Left);
        app
    }

    #[test]
    fn saved_cursor_survives_a_restart() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            let pos = cursor(&app);
            ctrl(&mut app, 'q');
            let id = app.board().unwrap().meta.id.clone();
            // A new App reads everything back from disk.
            let mut app = App::new(Some(id)).unwrap();
            app.mode = AppMode::CardDetail;
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(cursor(&app), pos);
        });
    }

    #[test]
    fn saved_cursor_is_restored_on_reopening() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            let pos = cursor(&app);
            assert_ne!(pos, (3, 1));
            ctrl(&mut app, 'q');
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(cursor(&app), pos);
        });
    }

    #[test]
    fn ctrl_s_also_remembers_the_position() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            let pos = cursor(&app);
            ctrl(&mut app, 's');
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(cursor(&app), pos);
        });
    }

    #[test]
    fn discarded_edit_does_not_remember_the_position() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Char('y'));
            let card = app.board().unwrap().current_card().unwrap();
            assert_eq!(card.description_cursor, None);
            press(&mut app, KeyCode::Char('e'));
            // Fresh editor: cursor at the end of the (empty) saved text.
            assert_eq!(cursor(&app), (0, 0));
        });
    }

    #[test]
    fn moving_the_cursor_after_the_last_save_is_not_remembered() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            let saved = cursor(&app);
            ctrl(&mut app, 's');
            press(&mut app, KeyCode::Up);
            ctrl(&mut app, 'q');
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(cursor(&app), saved);
        });
    }

    #[test]
    fn cursor_only_session_writes_nothing() {
        with_temp_dir(|| {
            let mut app = app_with_moved_cursor();
            ctrl(&mut app, 'q');
            let before = app.board().unwrap().current_card().unwrap().clone();
            press(&mut app, KeyCode::Char('e'));
            press(&mut app, KeyCode::Up);
            app.status_message = None;
            ctrl(&mut app, 'q');
            assert!(matches!(app.mode, AppMode::CardDetail));
            assert!(app.status_message.is_none(), "no 'Saved' toast");
            let after = app.board().unwrap().current_card().unwrap();
            assert_eq!(after.updated_at, before.updated_at);
            assert_eq!(after.description_cursor, before.description_cursor);
            assert_eq!(after.history.len(), before.history.len());
        });
    }

    fn render_frame(app: &App) {
        let backend = ratatui::backend::TestBackend::new(100, 30);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|f| crate::ui::render(f, app))
            .expect("render succeeds");
    }

    #[test]
    fn e2e_find_replace_chips_help_and_persistence() {
        with_temp_dir(|| {
            let mut meta = board_store::create_board("Test".into()).unwrap();
            let list = crate::test_support::add_list(&mut meta, "To Do");
            let mut card = Card::new("Card".into());
            card.description = "Token one\ntoken two\nTOKEN three".into();
            crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));

            let mut app = App::new(Some(meta.id.clone())).unwrap();
            // Board view -> Card detail -> Description editor
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.mode, AppMode::CardDetail);
            press(&mut app, KeyCode::Char('e'));
            assert_eq!(app.mode, AppMode::Insert);

            // Open Find (Ctrl+F), type regex query, render frame
            ctrl(&mut app, 'f');
            for c in "t.ken".chars() {
                press(&mut app, KeyCode::Char(c));
            }
            render_frame(&app);

            // Open Help over the live Find bar (F1) and close it (Esc) — bar stays open
            press(&mut app, KeyCode::F(1));
            assert_eq!(app.mode, AppMode::Help);
            render_frame(&app);
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.mode, AppMode::Insert);

            // Expand into Find & Replace (Ctrl+R) — focus lands on Replace because query is non-empty
            ctrl(&mut app, 'r');
            for c in "session".chars() {
                press(&mut app, KeyCode::Char(c));
            }
            render_frame(&app);

            // Tab to [Replace] (1st Tab), then [All] (2nd Tab), activate with Enter
            press(&mut app, KeyCode::Tab);
            press(&mut app, KeyCode::Tab);
            render_frame(&app);
            press(&mut app, KeyCode::Enter);
            assert_eq!(
                app.status_message.as_ref().map(|(s, _)| s.as_str()),
                Some("Replaced 3 occurrences")
            );

            // Esc closes Find bar (does NOT open discard dialog even though buffer is modified)
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.mode, AppMode::Insert);
            assert!(app.dialog.is_none());

            // Save & close (Ctrl+Q), then reload from disk and verify persistence
            ctrl(&mut app, 'q');
            assert_eq!(app.mode, AppMode::CardDetail);
            assert!(app.insert.is_none());

            let reloaded = App::new(Some(meta.id)).unwrap();
            let saved = reloaded.board().unwrap().current_card().unwrap();
            assert_eq!(saved.description, "session one\nsession two\nsession three");
        });
    }

    #[test]
    fn e2e_find_paste_and_second_esc_opens_discard_dialog() {
        with_temp_dir(|| {
            let mut app = app_editing_description();
            // Open Find and paste into it via handle_paste
            ctrl(&mut app, 'f');
            crate::input::handle_paste(&mut app, "x\n".into()).unwrap();
            render_frame(&app);

            // First Esc closes Find bar only
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.mode, AppMode::Insert);
            assert!(app.dialog.is_none());

            // Second Esc opens ConfirmCancelEdit dialog
            press(&mut app, KeyCode::Esc);
            assert_eq!(app.mode, AppMode::Dialog);
            assert!(app.dialog.is_some());
        });
    }
}
