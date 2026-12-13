//! Focus mode (ADR-0039): the description full screen, read (`z`) and edited
//! (`e` with the board's full-screen editor on), through the real input →
//! render path. Text goldens for the layout; `_styles` goldens of the rows
//! around the viewport for the dimmed fringes and the TOC highlight, which
//! text cannot show.

use super::*;
use crate::command::Command;
use crate::term_caps::TermCaps;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Headings on three levels, paragraphs that wrap, more rows than a 30-row
/// screen shows.
const DOC: &str = "\
Preface before the first heading.

# Release plan
The plan for this release, in a paragraph long enough to wrap once at the read view's width.

## Setup
Install the toolchain.
- one
- two

### Linux
Use the package manager of your **distribution**, then check the version.

### macOS
Use Homebrew.

## Release
Tag, build, publish.
1. tag
2. build
3. publish

## Afterwards
Announce it.
Close the milestone.
Plan the next one.

## Notes
- note 1
- note 2
- note 3
- note 4
- note 5
- note 6
- note 7
- note 8
- note 9
- note 10
- note 11
- note 12
- note 13
- note 14
- note 15
- note 16
- note 17
- note 18
- note 19
- note 20
Done.";

/// Board view with the demo card selected and its description set to `DOC`.
fn app_with_doc() -> App {
    let id = seed_demo_board();
    let mut app = App::new(Some(id)).unwrap();
    set_description(&mut app, DOC);
    app
}

/// A key without the 100×30 render `press` does: the first frame is the
/// golden's own (views keep their scroll from it).
fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    crate::input::handle_input(app, KeyEvent::new(code, modifiers)).unwrap();
}

fn plain(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

fn apply(app: &mut App, cmd: Command) {
    app.apply(cmd).unwrap();
}

/// The rows from the title through the second row below the viewport's top:
/// the upper fringe, where dimming and the TOC show.
fn top_rows(buffer: &Buffer) -> String {
    styled_region(buffer, Rect::new(0, 0, buffer.area.width, 6))
}

/// Let the table of contents' time run out, as the UI tick does.
fn expire_toc(app: &mut App) {
    let later = std::time::Instant::now() + crate::outline::PEEK_TTL;
    if let Some(view) = &mut app.focus {
        view.toc.tick(later);
    }
    if let Some(handler) = &mut app.insert {
        handler.tick(later);
    }
}

/// The last six rows: the lower fringe and the hint.
fn bottom_rows(buffer: &Buffer) -> String {
    let h = buffer.area.height;
    styled_region(buffer, Rect::new(0, h - 6, buffer.area.width, 6))
}

#[test]
fn snapshot_focus_view_opens_at_the_start() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        plain(&mut app, KeyCode::Char('z'));
        assert_eq!(app.mode, AppMode::Focus);
        let buffer = render_to_buffer(&app);
        let screen = buffer_to_string(&buffer);
        // Title row, hint row, no board, no frame.
        assert!(screen.lines().next().unwrap().contains("Fix login flow"));
        assert!(screen.lines().last().unwrap().contains("?:help"));
        assert!(
            !screen.contains("To Do") && !screen.contains('┌'),
            "{screen}"
        );
        insta::assert_snapshot!(screen);
        insta::assert_snapshot!("focus_view_opens_at_the_start_bottom", bottom_rows(&buffer));
    });
}

/// `PgDn` jumps heading by heading: each lands on the viewport's first row
/// with the two rows above it dimmed, and the contents show over the left
/// side for a while.
#[test]
fn snapshot_focus_view_heading_jumps() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        // Pinned, but 100 columns have no room: it pops up while jumping.
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('z'));
        let _ = render_to_buffer(&app);
        for _ in 0..3 {
            plain(&mut app, KeyCode::PageDown);
            let _ = render_to_buffer(&app);
        }
        let buffer = render_to_buffer(&app);
        insta::assert_snapshot!(buffer_to_string(&buffer));
        insta::assert_snapshot!("focus_view_heading_jumps_styles", top_rows(&buffer));

        expire_toc(&mut app);
        let buffer = render_to_buffer(&app);
        let screen = buffer_to_string(&buffer);
        assert!(
            screen.lines().nth(4).unwrap().contains("### Linux"),
            "heading on the first viewport row:\n{screen}"
        );
        assert!(!screen.contains('│'), "{screen}");
        insta::assert_snapshot!("focus_view_heading_jumps_after", screen);
        insta::assert_snapshot!("focus_view_heading_jumps_after_styles", top_rows(&buffer));
    });
}

#[test]
fn snapshot_focus_view_at_the_end() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        plain(&mut app, KeyCode::Char('z'));
        let _ = render_to_buffer(&app);
        plain(&mut app, KeyCode::End);
        let buffer = render_to_buffer(&app);
        let screen = buffer_to_string(&buffer);
        let rows: Vec<&str> = screen.lines().collect();
        // The last line sits above three empty fringe rows: the end.
        assert!(rows[25].contains("Done."), "{screen}");
        assert!(
            rows[26..=28].iter().all(|r| r.trim().is_empty()),
            "{screen}"
        );
        insta::assert_snapshot!(screen);
        insta::assert_snapshot!("focus_view_at_the_end_styles", top_rows(&buffer));
    });
}

/// Wide enough: the pinned contents sit left of the centered text, the
/// current heading accented and bold, its parents bold.
#[test]
fn snapshot_focus_view_pinned_contents() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('z'));
        let _ = render_to_buffer_sized(&app, 160, 30);
        for _ in 0..4 {
            plain(&mut app, KeyCode::PageDown);
            let _ = render_to_buffer_sized(&app, 160, 30);
        }
        let buffer = render_to_buffer_sized(&app, 160, 30);
        let screen = buffer_to_string(&buffer);
        assert!(
            !screen.contains('│'),
            "pinned: no panel separator\n{screen}"
        );
        insta::assert_snapshot!(screen);
        insta::assert_snapshot!("focus_view_pinned_contents_styles", top_rows(&buffer));
    });
}

/// Pinned but too narrow: the contents only show while navigating.
#[test]
fn snapshot_focus_view_narrow_with_navigator() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('z'));
        let _ = render_to_buffer_sized(&app, 60, 24);
        let closed = buffer_to_string(&render_to_buffer_sized(&app, 60, 24));
        assert!(!closed.contains('│'), "no room to pin:\n{closed}");
        plain(&mut app, KeyCode::Char('o'));
        plain(&mut app, KeyCode::Down);
        plain(&mut app, KeyCode::Down);
        let buffer = render_to_buffer_sized(&app, 60, 24);
        insta::assert_snapshot!(buffer_to_string(&buffer));
        // Enter closes the navigator, staying where it jumped.
        plain(&mut app, KeyCode::Enter);
        let screen = render_to_string_sized(&app, 60, 24);
        assert!(!screen.contains('│'), "{screen}");
        assert!(
            screen.lines().nth(4).unwrap().contains("## Setup"),
            "{screen}"
        );
    });
}

#[test]
fn snapshot_focus_view_without_headings_or_text() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        set_description(&mut app, "");
        plain(&mut app, KeyCode::Char('z'));
        insta::assert_snapshot!("focus_view_empty", render_to_string(&app));
        // No headings: `o` says so, nothing opens.
        plain(&mut app, KeyCode::Char('o'));
        assert_eq!(
            app.status_message.as_ref().map(|(m, _)| m.as_str()),
            Some(crate::outline::NO_HEADINGS)
        );
        assert!(!app.focus.as_ref().unwrap().toc.visible());
    });
}

#[test]
fn snapshot_help_focus_view() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        app.version = "vTEST";
        plain(&mut app, KeyCode::Char('z'));
        plain(&mut app, KeyCode::Char('?'));
        assert_eq!(app.mode, AppMode::Help);
        insta::assert_snapshot!(render_to_string(&app));
        plain(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Focus);
    });
}

/// The focus editor: the same layout around the textarea, the cursor where
/// the last save left it (the end), the hint for the editor.
#[test]
fn snapshot_focus_editor() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetFocusEditor { on: true });
        plain(&mut app, KeyCode::Char('e'));
        assert_eq!(app.mode, AppMode::Insert);
        let buffer = render_to_buffer(&app);
        let screen = buffer_to_string(&buffer);
        assert!(screen.lines().last().unwrap().contains("F1 / Ctrl+H:help"));
        assert!(!screen.contains("(editing description)"), "{screen}");
        insta::assert_snapshot!(screen);
        insta::assert_snapshot!("focus_editor_styles", top_rows(&buffer));
    });
}

/// `PgUp` from the end: the section start (Notes), then heading by heading
/// (Afterwards, Release); the
/// heading goes to the viewport's top, the fringe above shows what precedes
/// it, dimmed, in the editor's colors.
#[test]
fn snapshot_focus_editor_heading_jumps() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetFocusEditor { on: true });
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('e'));
        let _ = render_to_buffer(&app);
        for _ in 0..3 {
            plain(&mut app, KeyCode::PageUp);
            let _ = render_to_buffer(&app);
        }
        insta::assert_snapshot!(render_to_string(&app));
        expire_toc(&mut app);
        let buffer = render_to_buffer(&app);
        let screen = buffer_to_string(&buffer);
        assert!(
            screen.lines().nth(4).unwrap().contains("## Release"),
            "{screen}"
        );
        insta::assert_snapshot!("focus_editor_heading_jumps_after", screen);
        insta::assert_snapshot!("focus_editor_heading_jumps_styles", top_rows(&buffer));
    });
}

#[test]
fn snapshot_focus_editor_pinned_contents_and_find() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetFocusEditor { on: true });
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('e'));
        key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
        for c in "plan".chars() {
            plain(&mut app, KeyCode::Char(c));
        }
        let buffer = render_to_buffer_sized(&app, 150, 30);
        insta::assert_snapshot!(buffer_to_string(&buffer));
        insta::assert_snapshot!(
            "focus_editor_pinned_contents_and_find_bottom",
            bottom_rows(&buffer)
        );
    });
}

#[test]
fn snapshot_focus_editor_paste_mode_and_discard_prompt() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetFocusEditor { on: true });
        plain(&mut app, KeyCode::Char('e'));
        key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
        plain(&mut app, KeyCode::Char('!'));
        // The toast covers the title row's end for a while; then the badge shows.
        assert!(
            render_to_string(&app)
                .lines()
                .next()
                .unwrap()
                .ends_with("Paste mode on")
        );
        app.status_message = None;
        let screen = render_to_string(&app);
        assert!(
            screen.lines().next().unwrap().ends_with("PASTE MODE"),
            "{screen}"
        );
        insta::assert_snapshot!("focus_editor_paste_mode", screen);
        plain(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, AppMode::Dialog);
        insta::assert_snapshot!("focus_editor_discard_prompt", render_to_string(&app));
    });
}

/// The popup editor navigates by heading too; its contents show over the
/// popup's left side.
#[test]
fn snapshot_description_editor_heading_jumps_without_outline() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        // Pinned or not, the popup never shows an outline; `Ctrl+O` does
        // nothing there.
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Enter);
        plain(&mut app, KeyCode::Char('e'));
        let _ = render_to_buffer(&app);
        plain(&mut app, KeyCode::PageUp);
        plain(&mut app, KeyCode::PageUp);
        key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
        let screen = render_to_string(&app);
        assert!(!screen.contains('┊'), "{screen}");
        insta::assert_snapshot!(screen);
    });
}

/// The fringe dims per tier: blended RGB (quantized on 256 colors), the
/// console's half-bright attribute and dark gray on the Linux console.
#[test]
fn snapshot_focus_view_fringe_styles_per_tier() {
    with_temp_dir(|| {
        for (name, caps) in [
            ("focus_view_fringe_styles_256", super::ansi256()),
            ("focus_view_fringe_styles_linux_tty", TermCaps::linux_tty()),
        ] {
            let mut app = app_with_doc();
            app.caps = caps;
            plain(&mut app, KeyCode::Char('z'));
            let _ = render_to_buffer(&app);
            plain(&mut app, KeyCode::PageDown);
            plain(&mut app, KeyCode::PageDown);
            let buffer = render_to_buffer(&app);
            insta::assert_snapshot!(name, top_rows(&buffer));
        }
    });
}

/// No terminal is too small: every size renders without a panic, in the view,
/// the editor (with its find bar) and with the contents shown.
#[test]
fn focus_mode_renders_at_any_size() {
    with_temp_dir(|| {
        let widths = (1..5).chain((1..=24).map(|w| w * 5));
        let sizes = widths.flat_map(|w| (1..=9).chain([30]).map(move |h| (w, h)));
        let mut view = app_with_doc();
        apply(&mut view, Command::SetTocPinned { pinned: true });
        plain(&mut view, KeyCode::Char('z'));
        plain(&mut view, KeyCode::Char('o'));
        let mut editor = app_with_doc();
        apply(&mut editor, Command::SetFocusEditor { on: true });
        plain(&mut editor, KeyCode::Char('e'));
        key(&mut editor, KeyCode::Char('r'), KeyModifiers::CONTROL);
        for (w, h) in sizes {
            for app in [&mut view, &mut editor] {
                let _ = render_to_buffer_sized(app, w, h);
                // Jumps between sizes keep the state renderable.
                plain(app, KeyCode::PageUp);
                let _ = render_to_buffer_sized(app, w, h);
            }
        }
    });
}

/// Too narrow to pin the outline beside centered text (110 columns): the
/// outline and the text are centered together instead. A long outline
/// scrolls with the current heading and gets its own scroll bar.
#[test]
fn snapshot_focus_view_pinned_outline_centered_with_the_text() {
    with_temp_dir(|| {
        let mut app = app_with_doc();
        apply(&mut app, Command::SetTocPinned { pinned: true });
        plain(&mut app, KeyCode::Char('z'));
        let buffer = render_to_buffer_sized(&app, 110, 30);
        let screen = buffer_to_string(&buffer);
        let row = screen.lines().nth(4).unwrap();
        assert!(
            row.contains("Release plan") && row.contains("Preface"),
            "{screen}"
        );
        assert!(row.find("Preface").unwrap() > 55 - 40, "text moved right");
        insta::assert_snapshot!(screen);

        let long: String = (1..=30)
            .map(|i| format!("## Step {i}\nDo step {i}.\n"))
            .collect();
        set_description(&mut app, &long);
        plain(&mut app, KeyCode::Home);
        let _ = render_to_buffer_sized(&app, 110, 20);
        for _ in 0..20 {
            plain(&mut app, KeyCode::PageDown);
            let _ = render_to_buffer_sized(&app, 110, 20);
        }
        let buffer = render_to_buffer_sized(&app, 110, 20);
        insta::assert_snapshot!("focus_view_long_outline_scrolls", buffer_to_string(&buffer));
        insta::assert_snapshot!(
            "focus_view_long_outline_scrolls_styles",
            styled_region(&buffer, Rect::new(0, 4, 40, 12))
        );
    });
}

/// Not pinned, the outline stays out of the way when jumping — in the focus
/// view and the focus editor; only `Ctrl+O` shows it. The popup editor
/// shows none at all.
#[test]
fn an_unpinned_outline_shows_only_on_request() {
    with_temp_dir(|| {
        let separator = |app: &App| render_to_string(app).contains('┊');
        let mut view = app_with_doc();
        plain(&mut view, KeyCode::Char('z'));
        let mut editor = app_with_doc();
        apply(&mut editor, Command::SetFocusEditor { on: true });
        plain(&mut editor, KeyCode::Char('e'));
        let mut popup = app_with_doc();
        plain(&mut popup, KeyCode::Enter);
        plain(&mut popup, KeyCode::Char('e'));
        for (app, on_request) in [(&mut view, true), (&mut editor, true), (&mut popup, false)] {
            plain(app, KeyCode::PageUp);
            plain(app, KeyCode::PageDown);
            assert!(!separator(app), "{}", render_to_string(app));
            key(app, KeyCode::Char('o'), KeyModifiers::CONTROL);
            assert_eq!(separator(app), on_request, "{}", render_to_string(app));
        }
    });
}
