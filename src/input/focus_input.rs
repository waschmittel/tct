//! The focus view's keys (ADR-0039): read a card's description full screen,
//! scroll it, jump between headings, open the focus editor.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent};

use super::keymap::{self, Binding};
use super::shared_actions;
use crate::app::{App, AppMode};
use crate::outline::{self, NavKey};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    PreviousHeading,
    NextHeading,
    Navigate,
    Edit,
    PinToc,
    Close,
    Help,
    Quit,
}

/// Focus-view keymap; the help overlay renders from it.
pub static KEYMAP: &[Binding<Action>] = &[
    // Read
    Binding {
        code: KeyCode::Up,
        shift: None,
        action: Action::LineUp,
        keys: "↑ / ↓  k / j",
        help: "scroll a line",
        section: "Read",
    },
    Binding {
        code: KeyCode::Down,
        shift: None,
        action: Action::LineDown,
        keys: "↑ / ↓  k / j",
        help: "scroll a line",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char('k'),
        shift: None,
        action: Action::LineUp,
        keys: "↑ / ↓  k / j",
        help: "scroll a line",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char('j'),
        shift: None,
        action: Action::LineDown,
        keys: "↑ / ↓  k / j",
        help: "scroll a line",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char(' '),
        shift: None,
        action: Action::PageDown,
        keys: "space / b",
        help: "page down / up",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char('b'),
        shift: None,
        action: Action::PageUp,
        keys: "space / b",
        help: "page down / up",
        section: "Read",
    },
    Binding {
        code: KeyCode::Home,
        shift: None,
        action: Action::Top,
        keys: "home / end  g / G",
        help: "start / end",
        section: "Read",
    },
    Binding {
        code: KeyCode::End,
        shift: None,
        action: Action::Bottom,
        keys: "home / end  g / G",
        help: "start / end",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char('g'),
        shift: None,
        action: Action::Top,
        keys: "home / end  g / G",
        help: "start / end",
        section: "Read",
    },
    Binding {
        code: KeyCode::Char('G'),
        shift: None,
        action: Action::Bottom,
        keys: "home / end  g / G",
        help: "start / end",
        section: "Read",
    },
    // Headings
    Binding {
        code: KeyCode::PageUp,
        shift: None,
        action: Action::PreviousHeading,
        keys: "pgup / pgdn",
        help: "previous / next heading",
        section: "Headings",
    },
    Binding {
        code: KeyCode::PageDown,
        shift: None,
        action: Action::NextHeading,
        keys: "pgup / pgdn",
        help: "previous / next heading",
        section: "Headings",
    },
    Binding {
        code: KeyCode::Char('['),
        shift: None,
        action: Action::PreviousHeading,
        keys: "[ / ]",
        help: "previous / next heading",
        section: "Headings",
    },
    Binding {
        code: KeyCode::Char(']'),
        shift: None,
        action: Action::NextHeading,
        keys: "[ / ]",
        help: "previous / next heading",
        section: "Headings",
    },
    Binding {
        code: KeyCode::Char('o'),
        shift: None,
        action: Action::Navigate,
        keys: "o / ctrl+o",
        help: "outline: ↑/↓ j/k, esc",
        section: "Headings",
    },
    // App
    Binding {
        code: KeyCode::Char('e'),
        shift: None,
        action: Action::Edit,
        keys: "e",
        help: "edit here (full screen)",
        section: "App",
    },
    Binding {
        code: KeyCode::Char('t'),
        shift: None,
        action: Action::PinToc,
        keys: "t / f2",
        help: "pin outline on/off",
        section: "App",
    },
    Binding {
        code: KeyCode::F(2),
        shift: None,
        action: Action::PinToc,
        keys: "t / f2",
        help: "pin outline on/off",
        section: "App",
    },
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
        help: "help",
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
    let action = keymap::action_for(KEYMAP, key);
    let Some(view) = app.focus.as_mut() else {
        return Ok(());
    };
    if view.toc.navigating() {
        match outline::nav_key(key, true) {
            Some(NavKey::Up) => return jump(app, true).map(drop),
            Some(NavKey::Down) => return jump(app, false).map(drop),
            Some(NavKey::Close) => {
                view.toc.hide();
                return Ok(());
            }
            None => {}
        }
    }
    // Pinning is seen while navigating: the navigator stays open for it.
    if action != Some(Action::PinToc) {
        view.toc.hide();
    }
    match action {
        Some(action) => run(app, action),
        None => Ok(()),
    }
}

fn run(app: &mut App, action: Action) -> anyhow::Result<()> {
    let Some(view) = app.focus.as_mut() else {
        return Ok(());
    };
    match action {
        Action::LineUp => view.scroll(-1),
        Action::LineDown => view.scroll(1),
        Action::PageUp => view.scroll(-view.page()),
        Action::PageDown => view.scroll(view.page()),
        Action::Top => view.home(),
        Action::Bottom => view.end(),
        Action::PreviousHeading => {
            if jump(app, true)? {
                show_toc(app);
            }
        }
        Action::NextHeading => {
            if jump(app, false)? {
                show_toc(app);
            }
        }
        Action::Navigate => {
            if description(app).is_some_and(|d| view_has_headings(app, &d)) {
                if let Some(view) = app.focus.as_mut() {
                    view.toc.navigate();
                }
            } else {
                app.set_status(outline::NO_HEADINGS.into());
            }
        }
        Action::Edit => {
            if let Some(card) = app.focus_card().cloned() {
                app.edit_description(&card, true);
            }
        }
        Action::PinToc => shared_actions::toggle_toc_pinned(app)?,
        Action::Close => app.close_focus_view(),
        Action::Help => shared_actions::open_help(app),
        Action::Quit => app.should_quit = true,
    }
    Ok(())
}

fn description(app: &App) -> Option<String> {
    app.focus_card().map(|c| c.description.clone())
}

fn view_has_headings(app: &App, description: &str) -> bool {
    app.focus
        .as_ref()
        .is_some_and(|v| !v.outline(description).headings.is_empty())
}

/// The previous (`up`) or next heading; past the first/last, the start/end.
/// Without headings a page, as everywhere. Whether it jumped to a heading.
fn jump(app: &mut App, up: bool) -> anyhow::Result<bool> {
    let Some(description) = description(app) else {
        app.close_focus_view();
        return Ok(false);
    };
    let Some(view) = app.focus.as_mut() else {
        return Ok(false);
    };
    let outline = view.outline(&description);
    if outline.headings.is_empty() {
        let page = view.page();
        view.scroll(if up { -page } else { page });
        return Ok(false);
    }
    let at = view.reading();
    let stop = if up {
        outline::previous(&outline.rows, at)
    } else {
        outline::next(&outline.rows, at)
    };
    view.jump(stop, &outline);
    Ok(true)
}

fn show_toc(app: &mut App) {
    if app.mode == AppMode::Focus
        && let Some(view) = app.focus.as_mut()
    {
        view.toc.show(Instant::now());
    }
}

#[cfg(test)]
mod tests;
