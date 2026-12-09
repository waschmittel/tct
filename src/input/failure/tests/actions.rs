//! Commands that keys apply without a dialog or input: they toast the
//! report table's text once they landed (ADR-0033), else the failure.

use super::*;
use crate::command::Command;
use crate::test_support::{block, with_temp_dir};

/// The board view, then the card detail: `c`/`d` toggle the date stamps.
#[test]
fn toggling_date_stamps_reports_it_or_leaves_them() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        for detail in [false, true] {
            if detail {
                press(&mut app, KeyCode::Enter);
                assert_mode(&app, AppMode::CardDetail);
            }
            let meta = |app: &App| {
                let meta = &app.board().unwrap().meta;
                (meta.show_created_date, meta.show_updated_date)
            };
            press(&mut app, KeyCode::Char('c'));
            assert_eq!(status(&app), "Created dates shown");
            press(&mut app, KeyCode::Char('d'));
            assert_eq!(status(&app), "Updated dates shown");

            let blocked = block(&board_json(&app));
            press(&mut app, KeyCode::Char('c'));
            assert_toast(&app, "Not saved: ");
            press(&mut app, KeyCode::Char('d'));
            assert_toast(&app, "Not saved: ");
            assert_eq!(meta(&app), (true, true));
            blocked.lift();
            assert_matches_disk(&app);

            press(&mut app, KeyCode::Char('c'));
            assert_eq!(status(&app), "Created dates hidden");
            press(&mut app, KeyCode::Char('d'));
            assert_eq!(status(&app), "Updated dates hidden");
            assert_eq!(meta(&app), (false, false));
            assert_matches_disk(&app);
        }
    });
}

/// Toggle, reorder and delete show for themselves: no toast on success, the
/// failure's on failure, and the checklist stays as on disk.
#[test]
fn checklist_keys_toast_only_a_failure() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let card_id = app.board().unwrap().current_card_id().unwrap().clone();
        for text in ["one", "two"] {
            let text = text.into();
            let card_id = card_id.clone();
            app.apply(Command::AddChecklistItem { card_id, text })
                .unwrap();
        }
        press(&mut app, KeyCode::Enter);
        let items = |app: &App| -> Vec<(String, bool)> {
            let items = &card(app).checklist;
            items
                .iter()
                .map(|i| (i.text.clone(), i.completed))
                .collect()
        };
        let keys = [
            (KeyCode::Char(' '), KeyModifiers::empty()),
            (KeyCode::Down, KeyModifiers::SHIFT),
            (KeyCode::Char('x'), KeyModifiers::empty()),
        ];

        let blocked = block(&card_path(&app));
        for (code, modifiers) in keys {
            app.status_message = None;
            key(&mut app, code, modifiers);
            assert_toast(&app, "Not saved: ");
        }
        assert_eq!(items(&app), [("one".into(), false), ("two".into(), false)]);
        blocked.lift();
        assert_matches_disk(&app);

        for (code, modifiers) in keys {
            app.status_message = None;
            key(&mut app, code, modifiers);
            assert_eq!(status(&app), "");
        }
        // "one" was checked, moved below "two", then deleted.
        assert_eq!(items(&app), [("two".into(), false)]);
        assert_matches_disk(&app);
    });
}
