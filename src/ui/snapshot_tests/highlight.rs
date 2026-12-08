//! Markdown highlighting in the editor and the read view, through the real
//! input → render path. Every scenario has two goldens: `<name>` is the full
//! screen as text (wrapping, layout — for human review) and `<name>_styles`
//! the card popup with its style runs per row (colors are invisible in text).

use super::*;
use crate::term_caps::{ColorSupport, TermCaps};
use crate::test_support::MARKDOWN_VARIANTS;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

/// Tall enough for `MARKDOWN_VARIANTS` without scrolling.
const TALL: u16 = 120;

/// Long lines for wrapping: hanging indents, markup across the wrap, wide
/// chars and a tab, a long code line, a table wider than the popup.
const WRAPPING: &str = "\
- a list item with **bold text that runs across the wrap** and more words
> a citation long enough to wrap with *italic words across* the boundary
> continued

> [!warning]
> an alert body that is long enough to wrap onto a second row here

Wide: 日本語のテキスト **太字のテキストが折り返す** and `code with\ttab` end.

```
a long code line that soft-wraps in the editor but never in the read view
```

| a long header | that is wider than the popup | really wide |
|---|---|---|
| x | y | z |";

const SHORT: &str = "Some **bold** and `code` here, *one* more.\n# Head\n- item";

fn assert_screen(name: &str, buffer: &Buffer) {
    insta::assert_snapshot!(name, buffer_to_string(buffer));
    insta::assert_snapshot!(
        format!("{name}_styles"),
        styled_region(buffer, popup_area(buffer))
    );
}

fn key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    crate::input::handle_input(app, KeyEvent::new(code, modifiers)).unwrap();
}

fn repeat(app: &mut App, code: KeyCode, modifiers: KeyModifiers, n: usize) {
    for _ in 0..n {
        key(app, code, modifiers);
    }
}

/// The demo card's detail view. No render happens before the test's own:
/// the views keep their scroll position from the first render, which must be
/// at the golden's size.
fn app_with(description: &str, caps: TermCaps) -> App {
    let id = seed_demo_board();
    let mut app = App::new(Some(id)).unwrap();
    app.caps = caps;
    set_description(&mut app, description);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(app.mode, AppMode::CardDetail);
    app
}

fn editor_with(description: &str, caps: TermCaps) -> App {
    let mut app = app_with(description, caps);
    key(&mut app, KeyCode::Char('e'), KeyModifiers::NONE);
    assert_eq!(app.mode, AppMode::Insert);
    app
}

fn ansi256() -> TermCaps {
    TermCaps {
        color: ColorSupport::Ansi256,
        ..TermCaps::full()
    }
}

/// Every color inside the popup is one the tier can show.
fn assert_popup_colors(buffer: &Buffer, allowed: impl Fn(Color) -> bool) {
    let area = popup_area(buffer);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let c = &buffer[(x, y)];
            for color in [c.fg, c.bg] {
                assert!(allowed(color), "{color:?} at ({x}, {y})");
            }
        }
    }
}

fn ansi16(color: Color) -> bool {
    !matches!(color, Color::Rgb(..) | Color::Indexed(_))
}

fn no_rgb(color: Color) -> bool {
    !matches!(color, Color::Rgb(..))
}

// --- Editor ---

#[test]
fn editor_variants() {
    with_temp_dir(|| {
        let app = editor_with(MARKDOWN_VARIANTS, TermCaps::full());
        assert_screen(
            "editor_variants",
            &render_to_buffer_sized(&app, WIDTH, TALL),
        );
    });
}

#[test]
fn editor_variants_256() {
    with_temp_dir(|| {
        let app = editor_with(MARKDOWN_VARIANTS, ansi256());
        let buffer = render_to_buffer_sized(&app, WIDTH, TALL);
        assert_popup_colors(&buffer, no_rgb);
        assert_screen("editor_variants_256", &buffer);
    });
}

#[test]
fn editor_variants_linux_tty() {
    with_temp_dir(|| {
        let app = editor_with(MARKDOWN_VARIANTS, TermCaps::linux_tty());
        let buffer = render_to_buffer_sized(&app, WIDTH, TALL);
        assert_popup_colors(&buffer, ansi16);
        assert_screen("editor_variants_linux_tty", &buffer);
    });
}

#[test]
fn editor_wrapping() {
    with_temp_dir(|| {
        let app = editor_with(WRAPPING, TermCaps::full());
        assert_screen("editor_wrapping", &render_to_buffer_sized(&app, 60, 60));
    });
}

/// Typing goes through the same path: a word typed bold is highlighted.
#[test]
fn editor_typing() {
    with_temp_dir(|| {
        let mut app = editor_with(SHORT, TermCaps::full());
        for c in " **new**".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_screen("editor_typing", &render_to_buffer(&app));
    });
}

/// A selection across bold, markers, plain text and code keeps the markdown
/// modifiers under the selection color; the cursor sits on a code char.
#[test]
fn editor_selection() {
    with_temp_dir(|| {
        let mut app = editor_with(SHORT, TermCaps::full());
        repeat(&mut app, KeyCode::Up, KeyModifiers::NONE, 2);
        key(&mut app, KeyCode::Home, KeyModifiers::NONE);
        repeat(&mut app, KeyCode::Right, KeyModifiers::NONE, 7);
        repeat(&mut app, KeyCode::Right, KeyModifiers::SHIFT, 13);
        assert_screen("editor_selection", &render_to_buffer(&app));
    });
}

/// Find matches (bold, code, plain, heading) show over the highlighting.
#[test]
fn editor_find() {
    with_temp_dir(|| {
        let mut app = editor_with(SHORT, TermCaps::full());
        key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
        press(&mut app, KeyCode::Char('o'));
        assert_screen("editor_find", &render_to_buffer(&app));
    });
}

/// Paste mode only changes editing, not highlighting.
#[test]
fn editor_paste_mode() {
    with_temp_dir(|| {
        let mut app = editor_with(SHORT, TermCaps::full());
        key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
        assert_screen("editor_paste_mode", &render_to_buffer(&app));
    });
}

fn long_code_block() -> String {
    let code: Vec<String> = (1..=40).map(|i| format!("line {i} **not bold**")).collect();
    format!(
        "Intro **bold**\n```\n{}\n```\nAfter `code`[^1].\n\n[^1]: Note.",
        code.join("\n")
    )
}

/// Scrolled to the end: the fence opened above the viewport still makes the
/// visible lines code, and the text after it is styled again. Same in
/// `read_view_scrolled`.
#[test]
fn editor_scrolled() {
    with_temp_dir(|| {
        let app = editor_with(&long_code_block(), TermCaps::full());
        assert_screen("editor_scrolled", &render_to_buffer(&app));
    });
}

// --- Read view ---

#[test]
fn read_view_variants() {
    with_temp_dir(|| {
        let app = app_with(MARKDOWN_VARIANTS, TermCaps::full());
        assert_screen(
            "read_view_variants",
            &render_to_buffer_sized(&app, WIDTH, TALL),
        );
    });
}

#[test]
fn read_view_variants_256() {
    with_temp_dir(|| {
        let app = app_with(MARKDOWN_VARIANTS, ansi256());
        let buffer = render_to_buffer_sized(&app, WIDTH, TALL);
        assert_popup_colors(&buffer, no_rgb);
        assert_screen("read_view_variants_256", &buffer);
    });
}

#[test]
fn read_view_variants_linux_tty() {
    with_temp_dir(|| {
        let app = app_with(MARKDOWN_VARIANTS, TermCaps::linux_tty());
        let buffer = render_to_buffer_sized(&app, WIDTH, TALL);
        assert_popup_colors(&buffer, ansi16);
        assert_screen("read_view_variants_linux_tty", &buffer);
    });
}

#[test]
fn read_view_wrapping() {
    with_temp_dir(|| {
        let app = app_with(WRAPPING, TermCaps::full());
        assert_screen("read_view_wrapping", &render_to_buffer_sized(&app, 60, 60));
    });
}

#[test]
fn read_view_scrolled() {
    with_temp_dir(|| {
        let mut app = app_with(&long_code_block(), TermCaps::full());
        // The scroll range is learned while rendering: render after each key.
        for _ in 0..60 {
            press(&mut app, KeyCode::PageDown);
        }
        assert_screen("read_view_scrolled", &render_to_buffer(&app));
    });
}
