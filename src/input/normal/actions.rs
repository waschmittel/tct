use crate::app::{App, AppMode};
use crate::command::{Command, MoveDir};
use crate::dialog::{
    archived_cards::ArchivedCards, archived_lists::ArchivedLists,
    confirm_archive_card::ConfirmArchiveCard, confirm_archive_list::ConfirmArchiveList,
    label_filter_picker::LabelFilterPicker, no_lists::NoLists,
};
use crate::export::Theme;
use crate::insert::{InsertSurface, line_editor};

use super::super::report;
use super::super::shared_actions::{self, has_selected_card};
use super::bindings::Action;

pub(super) fn run(app: &mut App, action: Action) -> anyhow::Result<()> {
    match action {
        Action::Quit => app.should_quit = true,
        Action::Help => shared_actions::open_help(app),
        Action::CloseBoard => app.close_board()?,
        Action::SelectListLeft => {
            if let Some(editor) = &mut app.editor {
                editor.select_list_left();
            }
        }
        Action::SelectListRight => {
            if let Some(editor) = &mut app.editor {
                editor.select_list_right();
            }
        }
        Action::SelectCardDown => {
            let search = app.search_active.then_some(app.search_query.as_str());
            if let Some(editor) = &mut app.editor {
                editor.select_card_down(search);
            }
        }
        Action::SelectCardUp => {
            let search = app.search_active.then_some(app.search_query.as_str());
            if let Some(editor) = &mut app.editor {
                editor.select_card_up(search);
            }
        }
        Action::MoveCardLeft => move_card_in_direction(app, MoveDir::Left)?,
        Action::MoveCardRight => move_card_in_direction(app, MoveDir::Right)?,
        Action::MoveCardUp => move_card_in_direction(app, MoveDir::Up)?,
        Action::MoveCardDown => move_card_in_direction(app, MoveDir::Down)?,
        Action::GrabCard => {
            if has_selected_card(app) {
                app.grab_active = true;
            }
        }
        Action::JumpFirstCard => {
            if let Some(editor) = &mut app.editor {
                editor.select_first_card();
            }
        }
        Action::JumpLastCard => {
            if let Some(editor) = &mut app.editor {
                editor.select_last_card();
            }
        }
        Action::SwitchBoardPrev => cycle_open_board(app, -1)?,
        Action::SwitchBoardNext => cycle_open_board(app, 1)?,
        Action::OpenCardDetail => {
            if let Some(editor) = &mut app.editor
                && editor.board().current_card_id().is_some()
            {
                editor.reset_detail_cursor();
                app.mode = AppMode::CardDetail;
            }
        }
        Action::CopyTitle => {
            if let Some(board) = app.board()
                && let Some(card) = board.current_card()
            {
                let title = card.title.clone();
                let what = format!("title '{title}'");
                app.copy_to_clipboard(title, &what);
            }
        }
        Action::EditDescription => shared_actions::edit_description(app),
        Action::EditTitle => shared_actions::edit_title(app, InsertSurface::BoardView),
        Action::NewCard => {
            if let Some(board) = app.board() {
                if board.lists.is_empty() {
                    // Nothing to put a card in: say so instead of opening a
                    // title input that could never be confirmed.
                    app.open_dialog(Box::new(NoLists));
                } else {
                    app.start_insert(Box::new(line_editor::NewCardTitle::new()));
                }
            }
        }
        Action::NewList => {
            if app.editor.is_some() {
                app.start_insert(Box::new(line_editor::NewListName::new()));
            }
        }
        Action::RenameList => {
            if let Some(board) = app.board()
                && let Some(list) = board.lists.get(board.selected_list)
            {
                let handler = line_editor::RenameList::new(list.id.clone(), &list.name);
                app.start_insert(Box::new(handler));
            }
        }
        Action::ArchiveList => {
            if let Some(board) = app.board()
                && !board.lists.is_empty()
            {
                app.open_dialog(Box::new(ConfirmArchiveList));
            }
        }
        Action::MoveListLeft => move_list_in_direction(app, MoveDir::Left)?,
        Action::MoveListRight => move_list_in_direction(app, MoveDir::Right)?,
        Action::ArchiveCard => {
            if has_selected_card(app) {
                app.open_dialog(Box::new(ConfirmArchiveCard));
            }
        }
        Action::ViewArchivedCards => {
            if let Some(board) = app.board() {
                let archived: Vec<_> = board.archived_cards().into_iter().cloned().collect();
                if archived.is_empty() {
                    app.set_status("No archived cards".into());
                } else {
                    app.open_dialog(Box::new(ArchivedCards {
                        cards: archived,
                        selected: 0,
                    }));
                }
            }
        }
        Action::ViewArchivedLists => {
            if let Some(editor) = &app.editor {
                let archived = editor.archived_lists();
                if archived.is_empty() {
                    app.set_status("No archived lists".into());
                } else {
                    app.open_dialog(Box::new(ArchivedLists {
                        lists: archived,
                        selected: 0,
                    }));
                }
            }
        }
        Action::Search => {
            app.search_query.clear();
            app.mode = AppMode::Command;
        }
        Action::FilterByLabel => {
            app.open_dialog(Box::new(LabelFilterPicker { selected_idx: 0 }));
        }
        Action::ClearFilters => {
            app.search_active = false;
            app.search_query.clear();
            if let Some(editor) = &mut app.editor {
                editor.set_label_filter(None);
            }
            app.set_status("Filters cleared".into());
        }
        Action::AssignLabels => shared_actions::open_label_picker(app),
        Action::ManageLabels => shared_actions::open_label_manager(app),
        Action::SetDueDate => shared_actions::set_due_date(app, InsertSurface::BoardView),
        Action::CardHistoryDialog => shared_actions::open_card_history(app),
        Action::ExportPdf => app.open_export_dialog(Theme::Mono)?,
        Action::ExportPdfColor => app.open_export_dialog(Theme::Color)?,
        Action::Commit => commit_to_git(app),
        Action::ToggleCreatedDate => shared_actions::toggle_created_date(app)?,
        Action::ToggleUpdatedDate => shared_actions::toggle_updated_date(app)?,
        Action::ToggleFocusEditor => shared_actions::toggle_focus_editor(app)?,
        Action::OpenFocusView => shared_actions::open_focus_view(app),
        Action::ClearDueDate => shared_actions::confirm_clear_due_date(app),
    }
    Ok(())
}

/// `C`: commit the data directory now (works whether or not commit-on-quit
/// is enabled).
fn commit_to_git(app: &mut App) {
    use crate::git_sync::{self, Outcome};
    let msg = match git_sync::commit() {
        Ok(Outcome::Committed(subject)) => format!("Committed: {subject}"),
        Ok(Outcome::Nothing) => "Nothing to commit".to_string(),
        Err(e) => e.to_string(),
    };
    app.set_status(msg);
}

/// Switch the open board to its neighbor in display order, wrapping around.
/// No-op with fewer than two boards.
fn cycle_open_board(app: &mut App, delta: isize) -> anyhow::Result<()> {
    let len = app.boards.len();
    if len < 2 {
        return Ok(());
    }
    let Some(current_id) = app.board().map(|b| &b.meta.id) else {
        return Ok(());
    };
    let Some(idx) = app.boards.iter().position(|b| &b.id == current_id) else {
        return Ok(());
    };
    let new_idx = (idx as isize + delta).rem_euclid(len as isize) as usize;
    let new_id = app.boards[new_idx].id.clone();
    app.load_board(&new_id)?;
    app.selected_board_idx = new_idx;
    app.set_status(format!("Switched to board '{}'", app.boards[new_idx].name));
    Ok(())
}

fn move_list_in_direction(app: &mut App, direction: MoveDir) -> anyhow::Result<()> {
    let Some(list_id) = app
        .board()
        .and_then(|b| b.lists.get(b.selected_list))
        .map(|l| l.id.clone())
    else {
        return Ok(());
    };
    report::apply(app, Command::MoveList { list_id, direction })
}

pub(super) fn move_card_in_direction(app: &mut App, direction: MoveDir) -> anyhow::Result<()> {
    let Some(card_id) = app.board().and_then(|b| b.current_card_id()).cloned() else {
        return Ok(());
    };
    report::apply(app, Command::MoveCard { card_id, direction })
}
