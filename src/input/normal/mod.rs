//! Normal mode: the board view. Keys in `bindings.rs`, what they do in
//! `actions.rs`.

use crossterm::event::{KeyCode, KeyEvent};

use crate::app::App;
use crate::command::MoveDir;

use super::keymap;
use actions::{move_card_in_direction, run};
pub use bindings::KEYMAP;

mod actions;
mod bindings;
#[cfg(test)]
mod tests;

pub fn handle(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    if app.grab_active {
        return handle_grab(app, key);
    }
    match keymap::action_for(KEYMAP, key) {
        Some(action) => run(app, action),
        None => Ok(()),
    }
}

/// Grab state: plain arrows move the grabbed card — usable on terminals
/// that never report Shift+arrows (Linux console). Every other key is
/// swallowed until the card is dropped, so the mode can't change
/// underneath an active grab.
fn handle_grab(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    let direction = match key.code {
        KeyCode::Left => MoveDir::Left,
        KeyCode::Right => MoveDir::Right,
        KeyCode::Up => MoveDir::Up,
        KeyCode::Down => MoveDir::Down,
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('m') => {
            app.grab_active = false;
            return Ok(());
        }
        _ => return Ok(()),
    };
    move_card_in_direction(app, direction)
}
