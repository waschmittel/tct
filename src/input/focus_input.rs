//! The focus view's keys (ADR-0039): read a card's description full screen,
//! scroll it, jump between headings, find in it, open the focus editor.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keymap::{self, Binding};
use super::shared_actions;
use crate::app::{App, AppMode};
use crate::insert::line_input::{LineKey, has_ctrl_or_cmd};
use crate::insert::markdown_editor::find::FindFocus;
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
    Find,
    FindNext,
    FindPrevious,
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
    // Find
    Binding {
        code: KeyCode::Char('/'),
        shift: None,
        action: Action::Find,
        keys: "/ / ctrl+f",
        help: "find",
        section: "Find",
    },
    Binding {
        code: KeyCode::Char('f'),
        shift: None,
        action: Action::Find,
        keys: "/ / ctrl+f",
        help: "find",
        section: "Find",
    },
    Binding {
        code: KeyCode::Char('n'),
        shift: None,
        action: Action::FindNext,
        keys: "n / N",
        help: "next / previous match",
        section: "Find",
    },
    Binding {
        code: KeyCode::Char('N'),
        shift: None,
        action: Action::FindPrevious,
        keys: "n / N",
        help: "next / previous match",
        section: "Find",
    },
    Binding {
        code: KeyCode::F(3),
        shift: Some(false),
        action: Action::FindNext,
        keys: "f3 / shift+f3",
        help: "next / previous match",
        section: "Find",
    },
    Binding {
        code: KeyCode::F(3),
        shift: Some(true),
        action: Action::FindPrevious,
        keys: "f3 / shift+f3",
        help: "next / previous match",
        section: "Find",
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
        help: "unmark matches / close",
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
    if app.focus.as_ref().is_some_and(|v| v.find_bar()) {
        return find_key(app, key);
    }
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
        Action::Find => {
            if let Some(d) = description(app)
                && let Some(view) = app.focus.as_mut()
            {
                view.open_find(&d);
            }
        }
        Action::FindNext => find_step(app, true),
        Action::FindPrevious => find_step(app, false),
        Action::Edit => {
            if let Some(card) = app.focus_card().cloned() {
                app.edit_description(&card, true);
            }
        }
        Action::PinToc => shared_actions::toggle_toc_pinned(app)?,
        Action::Close if view.find().is_some() => view.clear_find(),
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

/// `n`/`N`, `F3`/`Shift+F3`: the next or previous match; a toast when
/// there is none (or nothing was searched yet).
fn find_step(app: &mut App, forward: bool) {
    let Some(d) = description(app) else { return };
    let found = app.focus.as_mut().is_some_and(|v| v.find_step(&d, forward));
    if !found {
        app.set_status(NO_MATCHES.into());
    }
}

const NO_MATCHES: &str = "No matches";

/// A key while the Find bar is open — the editor's bar keys without
/// Replace (ADR-0025): the query edits and searches as typed, `Enter`/`↓`/
/// `F3` go to the next match, `Shift+Enter`/`↑`/`Shift+F3` to the previous,
/// `Tab` cycles the query and the `[Aa]` `[.*]` chips, `Esc` closes it with
/// the matches still marked.
fn find_key(app: &mut App, key: KeyEvent) -> anyhow::Result<()> {
    let Some(d) = description(app) else {
        app.close_focus_view();
        return Ok(());
    };
    let Some(view) = app.focus.as_mut() else {
        return Ok(());
    };
    let ctrl = has_ctrl_or_cmd(key.modifiers);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let Some(find) = view.find_mut() else {
        return Ok(());
    };
    let activate = matches!(key.code, KeyCode::Enter | KeyCode::Char(' '));
    match key.code {
        KeyCode::Esc => view.close_find_bar(),
        KeyCode::Char('q') if ctrl => view.close_find_bar(),
        KeyCode::F(1) => shared_actions::open_help(app),
        KeyCode::Char('h' | '?' | '/') if ctrl => shared_actions::open_help(app),
        KeyCode::Char('f') if ctrl => find.focus = FindFocus::Query,
        KeyCode::Tab if !shift => find.focus_next(),
        KeyCode::BackTab | KeyCode::Tab => find.focus_prev(),
        KeyCode::F(3) | KeyCode::Enter if shift => step(app, &d, false),
        KeyCode::Up => step(app, &d, false),
        KeyCode::F(3) | KeyCode::Down => step(app, &d, true),
        KeyCode::Char('c' | 'C') if alt => toggle(view, &d, true),
        KeyCode::F(4) => toggle(view, &d, true),
        KeyCode::Char('x' | 'X') if alt => toggle(view, &d, false),
        KeyCode::F(5) => toggle(view, &d, false),
        _ => match find.focus {
            FindFocus::Query => match find.query.handle_key(key) {
                LineKey::Edited => view.refind(&d),
                LineKey::Confirm => step(app, &d, true),
                LineKey::Cancel => view.close_find_bar(),
                LineKey::Ignored => {}
            },
            FindFocus::CaseSensitive if activate => toggle(view, &d, true),
            FindFocus::Regex if activate => toggle(view, &d, false),
            _ => {}
        },
    }
    Ok(())
}

fn step(app: &mut App, description: &str, forward: bool) {
    if let Some(view) = app.focus.as_mut() {
        view.find_step(description, forward);
    }
}

/// Flip case sensitivity (`case`) or regex mode and search again.
fn toggle(view: &mut crate::focus::FocusView, description: &str, case: bool) {
    if let Some(find) = view.find_mut() {
        if case {
            find.flip_case_sensitive();
        } else {
            find.flip_regex();
        }
    }
    view.refind(description);
}

/// A paste into the open bar's query: one line, searched as typed.
pub fn handle_paste(app: &mut App, text: &str) {
    let Some(d) = description(app) else { return };
    let Some(view) = app.focus.as_mut().filter(|v| v.find_bar()) else {
        return;
    };
    if let Some(find) = view.find_mut()
        && find.focus == FindFocus::Query
    {
        find.query.paste(text);
        view.refind(&d);
    }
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
