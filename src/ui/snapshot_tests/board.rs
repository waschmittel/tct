use super::*;

#[test]
fn snapshot_board_selector() {
    with_temp_dir(|| {
        seed_selector_boards();
        let app = App::new(None).unwrap();
        insta::assert_snapshot!(render_to_string(&app));
    });
}

#[test]
fn snapshot_board_view() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let app = App::new(Some(id)).unwrap();
        insta::assert_snapshot!(render_to_string(&app));
    });
}

#[test]
fn snapshot_board_view_commit_outside_git() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('C'));
        insta::assert_snapshot!(render_to_string(&app));
    });
}

#[test]
fn snapshot_board_view_search_active() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('/'));
        for ch in "dash".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        press(&mut app, KeyCode::Enter);
        insta::assert_snapshot!(render_to_string(&app));
    });
}

#[test]
fn snapshot_board_view_search_typing() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('/'));
        for ch in "token".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        assert_eq!(app.mode, AppMode::Command);
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// Wide chars take two columns: the caret follows the last one typed.
#[test]
fn snapshot_board_view_search_typing_wide_chars() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('/'));
        for ch in "日本語".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        let (screen, before_caret) = render_with_caret(&app, 2);
        assert_eq!(before_caret, "語");
        insta::assert_snapshot!(screen);
    });
}

/// A title wider than the screen scrolls by columns, caret at its end (the
/// input grows up to the screen first: `snapshot_tests::line_inputs`).
#[test]
fn snapshot_title_edit_scrolls_wide_chars() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('t'));
        let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        crate::input::handle_input(&mut app, ctrl_u).unwrap();
        let title = "日本語のタイトルはとても長くて入力欄には収まらない";
        for ch in format!("{title}、{title}").chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        let (screen, before_caret) = render_with_caret(&app, 2);
        assert_eq!(before_caret, "い");
        insta::assert_snapshot!(screen);
    });
}

/// A multi-line paste with a tab lands at the caret as one line.
#[test]
fn snapshot_title_edit_after_paste() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('t'));
        press(&mut app, KeyCode::Home);
        crate::input::handle_paste(&mut app, "Urgent:\r\n\tdo\tnow\n".into()).unwrap();
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(app.mode, AppMode::Insert);
        let (screen, before_caret) = render_with_caret(&app, 1);
        assert_eq!(before_caret, " ");
        insta::assert_snapshot!(screen);
    });
}

#[test]
fn snapshot_status_toast() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        app.set_status("Archived card 'Fix login flow'".into());
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// The toast is as wide as its text's columns: wide chars take two.
#[test]
fn snapshot_status_toast_wide_chars() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        let msg = "カード「ログインの修正」をアーカイブしました";
        app.set_status(msg.into());
        let screen = render_to_string(&app);
        assert!(screen.lines().next().unwrap().contains(msg), "{screen}");
        insta::assert_snapshot!(screen);
    });
}

/// Grab state: the status-bar chip flips to MOVE while `m` has a card
/// grabbed (arrow keys move it instead of navigating).
#[test]
fn snapshot_board_view_grab_mode() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        press(&mut app, KeyCode::Char('m'));
        assert!(app.grab_active);
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// Degraded tier (Linux console): the selected card gets a double-line
/// border instead of the heavy one — visible in the text golden.
#[test]
fn snapshot_board_view_linux_tty() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        app.caps = crate::term_caps::TermCaps::linux_tty();
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// Degraded tier: checklist marks render as `x` (✓ is missing from
/// console fonts).
#[test]
fn snapshot_card_detail_linux_tty() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        app.caps = crate::term_caps::TermCaps::linux_tty();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.mode, AppMode::CardDetail);
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// On the bottom tier no RGB color may survive to the terminal (the Linux
/// console collapses them to unreadable black/white), and the selected
/// card must keep a visible background. Style-level check — the text
/// goldens above can't see colors.
#[test]
fn linux_tty_render_has_no_rgb_and_visible_selection() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        app.caps = crate::term_caps::TermCaps::linux_tty();

        let buffer = render_to_buffer(&app);

        use ratatui::style::Color;
        let mut selection_bg_cells = 0;
        for cell in buffer.content.iter() {
            assert!(
                !matches!(cell.fg, Color::Rgb(..)) && !matches!(cell.bg, Color::Rgb(..)),
                "RGB color leaked into a degraded frame: {cell:?}"
            );
            if cell.bg == app.caps.selection_bg() {
                selection_bg_cells += 1;
            }
        }
        assert!(
            selection_bg_cells > 0,
            "selected card background not visible"
        );
    });
}

#[test]
fn snapshot_board_view_empty() {
    with_temp_dir(|| {
        let meta = crate::model::board::BoardMeta::new("Empty".into());
        board_store::save_board(&meta).unwrap();
        let app = App::new(Some(meta.id.clone())).unwrap();
        insta::assert_snapshot!(render_to_string(&app));
    });
}
