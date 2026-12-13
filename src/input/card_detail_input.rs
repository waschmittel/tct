use crossterm::event::{KeyCode, KeyEvent};

use crate::app::{App, AppMode};
use crate::command::Command;
use crate::export::Theme;
use crate::insert::{InsertSurface, line_editor};
use crate::model::id::CardId;

use super::keymap::{self, Binding};
use super::{report, shared_actions};

#[derive(Clone, Copy)]
pub enum Action {
    Close,
    ItemUp,
    ItemDown,
    ScrollDown,
    ScrollUp,
    ReorderItemDown,
    ReorderItemUp,
    ToggleItem,
    AddItem,
    DeleteItem,
    EditItem,
    EditDescription,
    EditTitle,
    CopyDescription,
    CopyChecklist,
    AssignLabels,
    ManageLabels,
    SetDueDate,
    ClearDueDate,
    ToggleCreatedDate,
    ToggleUpdatedDate,
    ToggleFocusEditor,
    OpenFocusView,
    HistoryDialog,
    ExportPdf,
    ExportPdfColor,
    Help,
    Quit,
}

/// Card-detail keymap. Single definition of key → action → help text; the
/// help overlay renders from this table.
pub static KEYMAP: &[Binding<Action>] = &[
    // Card
    Binding {
        code: KeyCode::Char('t'),
        shift: None,
        action: Action::EditTitle,
        keys: "t",
        help: "edit title",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('e'),
        shift: None,
        action: Action::EditDescription,
        keys: "e",
        help: "edit description",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('z'),
        shift: None,
        action: Action::OpenFocusView,
        keys: "z",
        help: "read description full screen",
        section: "Card",
    },
    Binding {
        code: KeyCode::PageUp,
        shift: None,
        action: Action::ScrollUp,
        keys: "pgup/pgdn ←/→",
        help: "scroll description",
        section: "Card",
    },
    Binding {
        code: KeyCode::PageDown,
        shift: None,
        action: Action::ScrollDown,
        keys: "pgup/pgdn ←/→",
        help: "scroll description",
        section: "Card",
    },
    Binding {
        code: KeyCode::Left,
        shift: None,
        action: Action::ScrollUp,
        keys: "pgup/pgdn ←/→",
        help: "scroll description",
        section: "Card",
    },
    Binding {
        code: KeyCode::Right,
        shift: None,
        action: Action::ScrollDown,
        keys: "pgup/pgdn ←/→",
        help: "scroll description",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('y'),
        shift: None,
        action: Action::CopyDescription,
        keys: "y",
        help: "copy description",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('Y'),
        shift: None,
        action: Action::CopyChecklist,
        keys: "Y",
        help: "copy checklist (md)",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('h'),
        shift: None,
        action: Action::HistoryDialog,
        keys: "h",
        help: "view change history",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('p'),
        shift: None,
        action: Action::ExportPdf,
        keys: "p",
        help: "export as PDF",
        section: "Card",
    },
    Binding {
        code: KeyCode::Char('P'),
        shift: None,
        action: Action::ExportPdfColor,
        keys: "P",
        help: "export as color PDF",
        section: "Card",
    },
    // Checklist
    Binding {
        code: KeyCode::Up,
        shift: Some(false),
        action: Action::ItemUp,
        keys: "↑ / ↓",
        help: "navigate items",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Down,
        shift: Some(false),
        action: Action::ItemDown,
        keys: "↑ / ↓",
        help: "navigate items",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Up,
        shift: Some(true),
        action: Action::ReorderItemUp,
        keys: "shift+↑/↓",
        help: "reorder item",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Down,
        shift: Some(true),
        action: Action::ReorderItemDown,
        keys: "shift+↑/↓",
        help: "reorder item",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Char(' '),
        shift: None,
        action: Action::ToggleItem,
        keys: "space",
        help: "toggle item",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Char('a'),
        shift: None,
        action: Action::AddItem,
        keys: "a",
        help: "add item",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Enter,
        shift: None,
        action: Action::EditItem,
        keys: "enter",
        help: "edit item",
        section: "Checklist",
    },
    Binding {
        code: KeyCode::Char('x'),
        shift: None,
        action: Action::DeleteItem,
        keys: "x",
        help: "delete item",
        section: "Checklist",
    },
    // Labels & Due
    Binding {
        code: KeyCode::Char('l'),
        shift: None,
        action: Action::AssignLabels,
        keys: "l",
        help: "assign / remove labels",
        section: "Labels & Due",
    },
    Binding {
        code: KeyCode::Char('L'),
        shift: None,
        action: Action::ManageLabels,
        keys: "L",
        help: "manage labels",
        section: "Labels & Due",
    },
    Binding {
        code: KeyCode::Char('u'),
        shift: None,
        action: Action::SetDueDate,
        keys: "u",
        help: "set due date",
        section: "Labels & Due",
    },
    Binding {
        code: KeyCode::Char('U'),
        shift: None,
        action: Action::ClearDueDate,
        keys: "U",
        help: "clear due date",
        section: "Labels & Due",
    },
    // View
    Binding {
        code: KeyCode::Char('c'),
        shift: None,
        action: Action::ToggleCreatedDate,
        keys: "c",
        help: "show/hide created date",
        section: "View",
    },
    Binding {
        code: KeyCode::Char('d'),
        shift: None,
        action: Action::ToggleUpdatedDate,
        keys: "d",
        help: "show/hide updated date",
        section: "View",
    },
    Binding {
        code: KeyCode::Char('E'),
        shift: None,
        action: Action::ToggleFocusEditor,
        keys: "E",
        help: "full-screen editor on/off",
        section: "View",
    },
    // App
    Binding {
        code: KeyCode::Esc,
        shift: None,
        action: Action::Close,
        keys: "esc",
        help: "close",
        section: "App",
    },
    Binding {
        code: KeyCode::Char('?'),
        shift: None,
        action: Action::Help,
        keys: "?",
        help: "",
        section: "App",
    },
    Binding {
        code: KeyCode::Char('q'),
        shift: None,
        action: Action::Quit,
        keys: "q",
        help: "quit",
        section: "App",
    },
];

pub fn handle(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    match keymap::action_for(KEYMAP, key) {
        Some(action) => run(app, action),
        None => Ok(()),
    }
}

/// PgUp/PgDn and ←/→ move the description by a single line.
const SCROLL_LINES: usize = 1;

fn run(app: &mut App, action: Action) -> anyhow::Result<()> {
    match action {
        Action::Close => {
            if let Some(editor) = &mut app.editor {
                editor.reset_detail_cursor();
            }
            app.mode = AppMode::Normal;
        }
        Action::ItemDown => {
            if let Some(editor) = &mut app.editor {
                editor.detail_item_down();
            }
        }
        Action::ItemUp => {
            if let Some(editor) = &mut app.editor {
                editor.detail_item_up();
            }
        }
        Action::ScrollDown => scroll_description(app, true),
        Action::ScrollUp => scroll_description(app, false),
        Action::ReorderItemDown => {
            if let Some(item) = selected_item(app)
                && item.idx + 1 < item.count
            {
                report::apply(
                    app,
                    Command::ReorderChecklistItem {
                        card_id: item.card_id,
                        from: item.idx,
                        to: item.idx + 1,
                    },
                )?;
            }
        }
        Action::ReorderItemUp => {
            if let Some(item) = selected_item(app)
                && item.idx > 0
            {
                report::apply(
                    app,
                    Command::ReorderChecklistItem {
                        card_id: item.card_id,
                        from: item.idx,
                        to: item.idx - 1,
                    },
                )?;
            }
        }
        Action::ToggleItem => {
            if let Some(item) = selected_item(app)
                && item.exists()
            {
                report::apply(
                    app,
                    Command::ToggleChecklistItem {
                        card_id: item.card_id,
                        item_idx: item.idx,
                    },
                )?;
            }
        }
        Action::AddItem => {
            if let Some(card_id) = app.board().and_then(|b| b.current_card_id()).cloned() {
                app.start_insert(Box::new(line_editor::NewChecklistItem::new(card_id)));
            }
        }
        Action::DeleteItem => {
            if let Some(item) = selected_item(app)
                && item.exists()
            {
                report::apply(
                    app,
                    Command::RemoveChecklistItem {
                        card_id: item.card_id,
                        item_idx: item.idx,
                    },
                )?;
            }
        }
        Action::EditItem => {
            if let Some(board) = app.board()
                && let Some(card) = board.current_card()
                && let Some(item) = card.checklist.get(board.detail_item_idx)
            {
                let handler = line_editor::EditChecklistItem::new(
                    card.id.clone(),
                    board.detail_item_idx,
                    &item.text,
                );
                app.start_insert(Box::new(handler));
            }
        }
        Action::EditDescription => shared_actions::edit_description(app),
        Action::EditTitle => shared_actions::edit_title(app, InsertSurface::CardDetail),
        Action::CopyDescription => {
            if let Some(card) = app.board().and_then(|b| b.current_card()) {
                let description = card.description.clone();
                let what = format!("description of '{}'", card.title);
                app.copy_to_clipboard(description, &what);
            }
        }
        Action::CopyChecklist => {
            let Some(card) = app.board().and_then(|b| b.current_card()) else {
                return Ok(());
            };
            if card.checklist.is_empty() {
                app.set_status("Checklist is empty".into());
            } else {
                let markdown = card.checklist_as_markdown();
                let what = format!("checklist of '{}'", card.title);
                app.copy_to_clipboard(markdown, &what);
            }
        }
        Action::AssignLabels => shared_actions::open_label_picker(app),
        Action::ManageLabels => shared_actions::open_label_manager(app),
        Action::SetDueDate => shared_actions::set_due_date(app, InsertSurface::CardDetail),
        Action::ClearDueDate => shared_actions::confirm_clear_due_date(app),
        Action::ToggleCreatedDate => shared_actions::toggle_created_date(app)?,
        Action::ToggleUpdatedDate => shared_actions::toggle_updated_date(app)?,
        Action::ToggleFocusEditor => shared_actions::toggle_focus_editor(app)?,
        Action::OpenFocusView => shared_actions::open_focus_view(app),
        Action::HistoryDialog => shared_actions::open_card_history(app),
        Action::ExportPdf => app.open_export_dialog(Theme::Mono)?,
        Action::ExportPdfColor => app.open_export_dialog(Theme::Color)?,
        Action::Help => shared_actions::open_help(app),
        Action::Quit => app.should_quit = true,
    }
    Ok(())
}

/// The checklist cursor of the open card.
struct SelectedItem {
    card_id: CardId,
    idx: usize,
    /// Number of items on the card's checklist.
    count: usize,
}

impl SelectedItem {
    /// False on an empty checklist, where the cursor rests on nothing.
    fn exists(&self) -> bool {
        self.idx < self.count
    }
}

fn selected_item(app: &App) -> Option<SelectedItem> {
    let board = app.board()?;
    let card = board.current_card()?;
    Some(SelectedItem {
        card_id: card.id.clone(),
        idx: board.detail_item_idx,
        count: card.checklist.len(),
    })
}

fn scroll_description(app: &mut App, down: bool) {
    // Only the renderer knows the description's height; it records the
    // resulting limit for us.
    let max_scroll = app.board().map_or(0, |b| b.detail_max_scroll.get());
    if let Some(editor) = &mut app.editor {
        editor.scroll_detail(SCROLL_LINES, down, max_scroll);
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;

    use super::*;
    use crate::model::card::{Card, ChecklistItem};
    use crate::storage::board_store;
    use crate::test_support::with_temp_dir;

    fn setup_card_detail() -> App {
        let mut meta = board_store::create_board("Test".into()).unwrap();
        let list = crate::test_support::add_list(&mut meta, "To Do");
        let mut card = Card::new("Card".into());
        card.checklist = ["a", "b", "c"]
            .map(|text| ChecklistItem {
                text: text.into(),
                completed: false,
            })
            .into();
        card.due_date = Some(chrono::NaiveDate::from_ymd_opt(2099, 1, 1).unwrap());
        crate::test_support::put_cards(&meta.id, &list, std::slice::from_mut(&mut card));

        let mut app = App::new(Some(meta.id)).unwrap();
        app.mode = AppMode::CardDetail;
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        handle(app, KeyEvent::new(code, KeyModifiers::empty())).unwrap();
    }

    fn press_shift(app: &mut App, code: KeyCode) {
        handle(app, KeyEvent::new(code, KeyModifiers::SHIFT)).unwrap();
    }

    /// Through the top-level dispatcher, for keys that reach dialogs.
    fn dispatch(app: &mut App, c: char) {
        crate::input::handle_input(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()))
            .unwrap();
    }

    #[test]
    fn esc_returns_to_normal_mode_and_resets_scroll() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board_mut().unwrap().detail_scroll = 5;
            app.board_mut().unwrap().detail_item_idx = 2;

            press(&mut app, KeyCode::Esc);

            assert!(matches!(app.mode, AppMode::Normal));
            let board = app.board().unwrap();
            assert_eq!(board.detail_scroll, 0);
            assert_eq!(board.detail_item_idx, 0);
        });
    }

    #[test]
    fn down_arrow_navigates_checklist_with_clamp() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Down);
            assert_eq!(app.board().unwrap().detail_item_idx, 1);
            press(&mut app, KeyCode::Down);
            assert_eq!(app.board().unwrap().detail_item_idx, 2);
            // Already at last item — clamp
            press(&mut app, KeyCode::Down);
            assert_eq!(app.board().unwrap().detail_item_idx, 2);
        });
    }

    #[test]
    fn up_arrow_stops_at_zero() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board_mut().unwrap().detail_item_idx = 1;
            press(&mut app, KeyCode::Up);
            assert_eq!(app.board().unwrap().detail_item_idx, 0);
            press(&mut app, KeyCode::Up);
            assert_eq!(app.board().unwrap().detail_item_idx, 0);
        });
    }

    #[test]
    fn space_toggles_current_checklist_item() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char(' '));
            let card = app.board().unwrap().current_card().unwrap();
            assert!(card.checklist[0].completed);
            press(&mut app, KeyCode::Char(' '));
            let card = app.board().unwrap().current_card().unwrap();
            assert!(!card.checklist[0].completed);
        });
    }

    #[test]
    fn x_deletes_current_checklist_item_and_clamps_selection() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board_mut().unwrap().detail_item_idx = 2; // last
            press(&mut app, KeyCode::Char('x'));
            let board = app.board().unwrap();
            assert_eq!(board.current_card().unwrap().checklist.len(), 2);
            // selection moved back to new last
            assert_eq!(board.detail_item_idx, 1);
        });
    }

    #[test]
    fn shift_down_reorders_checklist_item() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press_shift(&mut app, KeyCode::Down);
            let board = app.board().unwrap();
            assert_eq!(board.detail_item_idx, 1);
            let cl = &board.current_card().unwrap().checklist;
            assert_eq!(cl[0].text, "b");
            assert_eq!(cl[1].text, "a");
            assert_eq!(cl[2].text, "c");
        });
    }

    #[test]
    fn capital_u_clears_due_date_and_logs() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press_shift(&mut app, KeyCode::Char('U'));
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(
                app.board()
                    .unwrap()
                    .current_card()
                    .unwrap()
                    .due_date
                    .is_some()
            );
            dispatch(&mut app, 'y');
            let card = app.board().unwrap().current_card().unwrap();
            assert!(card.due_date.is_none());
            // Card history should include "Cleared due date"
            assert!(card.history.iter().any(|h| h.action.contains("Cleared")));
        });
    }

    #[test]
    fn capital_u_then_n_keeps_due_date() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press_shift(&mut app, KeyCode::Char('U'));
            dispatch(&mut app, 'n');
            assert!(matches!(app.mode, AppMode::CardDetail));
            assert!(
                app.board()
                    .unwrap()
                    .current_card()
                    .unwrap()
                    .due_date
                    .is_some()
            );
        });
    }

    #[test]
    fn l_lowercase_opens_label_picker_dialog() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char('l'));
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(app.dialog.is_some());
        });
    }

    #[test]
    fn l_uppercase_opens_label_manager_dialog() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press_shift(&mut app, KeyCode::Char('L'));
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(app.dialog.is_some());
        });
    }

    #[test]
    fn t_starts_card_title_edit_with_prefill() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char('t'));
            assert!(matches!(app.mode, AppMode::Insert));
            let h = app.insert.as_ref().unwrap();
            assert_eq!(h.line_buffer(), Some("Card"));
        });
    }

    #[test]
    fn e_starts_description_editor() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char('e'));
            assert!(matches!(app.mode, AppMode::Insert));
            assert!(
                app.insert
                    .as_ref()
                    .unwrap()
                    .as_any()
                    .downcast_ref::<crate::insert::markdown_editor::MarkdownEditor>()
                    .is_some()
            );
        });
    }

    #[test]
    fn history_dialog_deletes_selected_entry_end_to_end() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press_shift(&mut app, KeyCode::Char('U'));
            dispatch(&mut app, 'y');
            assert_eq!(
                app.board().unwrap().current_card().unwrap().history.len(),
                1
            );
            dispatch(&mut app, 'h');
            dispatch(&mut app, 'x');
            dispatch(&mut app, 'y');
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(
                app.board()
                    .unwrap()
                    .current_card()
                    .unwrap()
                    .history
                    .is_empty()
            );
        });
    }

    #[test]
    fn c_and_d_toggle_the_date_stamps_in_card_detail() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char('c'));
            assert!(app.board().unwrap().meta.show_created_date);
            press(&mut app, KeyCode::Char('d'));
            assert!(app.board().unwrap().meta.show_updated_date);
            press(&mut app, KeyCode::Char('c'));
            assert!(!app.board().unwrap().meta.show_created_date);
            assert!(matches!(app.mode, AppMode::CardDetail));
        });
    }

    #[test]
    fn capital_u_without_due_date_opens_no_dialog() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.apply(Command::ClearDueDate {
                card_id: app.board().unwrap().current_card_id().unwrap().clone(),
            })
            .unwrap();
            press_shift(&mut app, KeyCode::Char('U'));
            assert!(matches!(app.mode, AppMode::CardDetail));
        });
    }

    #[test]
    fn h_opens_card_history_dialog() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            press(&mut app, KeyCode::Char('h'));
            assert!(matches!(app.mode, AppMode::Dialog));
            assert!(app.dialog.is_some());
        });
    }

    #[test]
    fn unmatched_keys_are_noop() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            let before_mode = app.mode.clone();
            // Use a key not bound in this mode.
            press(&mut app, KeyCode::Char('Z'));
            assert!(matches!(app.mode, AppMode::CardDetail));
            assert_eq!(
                std::mem::discriminant(&app.mode),
                std::mem::discriminant(&before_mode)
            );
        });
    }

    #[test]
    fn enter_on_existing_item_starts_edit_with_prefill() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board_mut().unwrap().detail_item_idx = 1; // "b"
            press(&mut app, KeyCode::Enter);
            assert!(matches!(app.mode, AppMode::Insert));
            let h = app.insert.as_ref().unwrap();
            assert_eq!(h.line_buffer(), Some("b"));
        });
    }

    #[test]
    fn page_down_scrolls_description() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            // The renderer reports the effective max scroll; simulate it.
            app.board().unwrap().detail_max_scroll.set(20);
            press(&mut app, KeyCode::PageDown);
            assert!(app.board().unwrap().detail_scroll > 0);
            press(&mut app, KeyCode::PageUp);
            assert_eq!(app.board().unwrap().detail_scroll, 0);
        });
    }

    #[test]
    fn arrow_keys_scroll_description() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board().unwrap().detail_max_scroll.set(20);
            press(&mut app, KeyCode::Right);
            assert_eq!(app.board().unwrap().detail_scroll, 1);
            press(&mut app, KeyCode::Left);
            assert_eq!(app.board().unwrap().detail_scroll, 0);
        });
    }

    #[test]
    fn scroll_up_responds_immediately_after_overscroll() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            // Stored scroll ran past the rendered max (e.g. layout change).
            app.board().unwrap().detail_max_scroll.set(10);
            app.board_mut().unwrap().detail_scroll = 50;
            press(&mut app, KeyCode::PageUp);
            assert_eq!(app.board().unwrap().detail_scroll, 9);
        });
    }

    #[test]
    fn scroll_down_clamps_to_rendered_max() {
        with_temp_dir(|| {
            let mut app = setup_card_detail();
            app.board().unwrap().detail_max_scroll.set(3);
            for _ in 0..10 {
                press(&mut app, KeyCode::PageDown);
            }
            assert_eq!(app.board().unwrap().detail_scroll, 3);
        });
    }
}
