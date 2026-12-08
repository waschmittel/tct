//! Command mode: the board view's `/` search prompt.

use crossterm::event::{KeyCode, KeyEvent};

use crate::app::{App, AppMode};

pub fn handle(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    match key.code {
        KeyCode::Esc => {
            app.search_active = false;
            app.search_query.clear();
            app.mode = AppMode::Normal;
        }
        KeyCode::Enter => {
            app.search_active = !app.search_query.is_empty();
            if app.search_active
                && let Some(editor) = &mut app.editor
            {
                editor.select_first_match(&app.search_query);
            }
            app.mode = AppMode::Normal;
        }
        KeyCode::Backspace => {
            app.search_query.pop();
        }
        KeyCode::Char(c) => {
            app.search_query.push(c);
        }
        _ => {}
    }
    Ok(())
}
