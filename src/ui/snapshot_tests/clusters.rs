//! Grapheme clusters whose width is not the sum of their chars (ADR-0034):
//! the editor, the read view and a line input measure them as ratatui draws
//! them, so nothing spills past the edge and the caret sits on its cluster.

use super::*;
use crate::text_units::DisplayCol;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

/// VS16, skin tone, ZWJ family, flag, keycap (per char 1, 4, 6, 2, 1 columns,
/// drawn in two cells each), combining acute, CJK, NBSP, U+3000.
const CLUSTERS: &[&str] = &[
    "❤\u{fe0f}",
    "👍\u{1f3fd}",
    "👨\u{200d}👩\u{200d}👧",
    "🇩🇪",
    "1\u{fe0f}\u{20e3}",
    "e\u{301}",
    "日",
    "\u{a0}",
    "\u{3000}",
];

/// Words `ab<g>`, enough of them to wrap at `WRAP_WIDTH`.
fn words(g: &str) -> String {
    vec![format!("ab{g}"); 30].join(" ")
}

/// The rows inside `area`'s border, as drawn (wide cells once).
fn inner_rows(buffer: &Buffer, area: Rect) -> Vec<String> {
    (area.top() + 1..area.bottom() - 1)
        .map(|y| row_text(buffer, y, area.left() + 1..area.right() - 1))
        .collect()
}

/// `s` without its ASCII spaces: what must survive wrapping.
fn ink(s: &str) -> String {
    s.chars().filter(|&c| c != ' ').collect()
}

/// The read view's description rows: up to the rule above the checklist.
fn read_view_rows(buffer: &Buffer) -> Vec<String> {
    inner_rows(buffer, popup_area(buffer))
        .into_iter()
        .take_while(|row| !row.starts_with('═'))
        .collect()
}

fn nonblank(rows: &[String]) -> usize {
    rows.iter()
        .filter(|r| !r.trim_matches(' ').is_empty())
        .count()
}

/// Both views draw every cluster whole within the popup: none is cut off at
/// the edge, as one measured narrower than drawn would be.
#[test]
fn both_views_wrap_clusters_as_drawn() {
    for g in CLUSTERS {
        with_temp_dir(|| {
            let id = seed_demo_board();
            let mut app = App::new(Some(id)).unwrap();
            let text = words(g);
            set_description(&mut app, &text);
            press(&mut app, KeyCode::Enter);
            let read = read_view_rows(&render_to_buffer(&app));
            press(&mut app, KeyCode::Char('e'));
            let buffer = render_to_buffer(&app);
            let edit = inner_rows(&buffer, popup_area(&buffer));

            assert_eq!(ink(&read.concat()), ink(&text), "read view, {g:?}");
            assert_eq!(ink(&edit.concat()), ink(&text), "editor, {g:?}");
            assert!(nonblank(&edit) > 1, "{g:?} does not wrap");
            assert!(nonblank(&read) > 1, "{g:?} does not wrap");
        });
    }
}

/// The editor's caret steps over whole clusters, its cell holds the whole
/// cluster, and it sits at the cluster's measured column.
#[test]
fn the_editor_caret_covers_whole_clusters() {
    for g in CLUSTERS {
        with_temp_dir(|| {
            let id = seed_demo_board();
            let mut app = App::new(Some(id)).unwrap();
            let text = format!("x{g}y{g}z");
            set_description(&mut app, &text);
            press(&mut app, KeyCode::Enter);
            press(&mut app, KeyCode::Char('e'));
            press(&mut app, KeyCode::Home);
            let mut prefix = String::new();
            for want in ["x", g, "y", g, "z"] {
                let buffer = render_to_buffer(&app);
                let area = popup_area(&buffer);
                let row = (area.top() + 1..area.bottom() - 1)
                    .find(|&y| row_text(&buffer, y, area.left()..area.right()).contains('x'))
                    .unwrap();
                let start = (area.left()..area.right())
                    .find(|&x| buffer[(x, row)].symbol() == "x")
                    .unwrap();
                let caret = (start..area.right())
                    .find(|&x| buffer[(x, row)].modifier.contains(Modifier::REVERSED))
                    .unwrap_or_else(|| panic!("no caret on {text:?}"));
                assert_eq!(buffer[(caret, row)].symbol(), want, "{text:?}");
                assert_eq!(
                    DisplayCol::from(caret - start),
                    DisplayCol::of(&prefix),
                    "{text:?} at {prefix:?}"
                );
                let drawn = row_text(&buffer, row, area.left()..area.right());
                assert!(drawn.contains(&text), "{text:?} drawn as {drawn:?}");
                prefix.push_str(want);
                press(&mut app, KeyCode::Right);
            }
        });
    }
}

/// A line input's caret (title edit) steps over whole clusters too.
#[test]
fn the_title_caret_steps_over_whole_clusters() {
    for g in CLUSTERS {
        with_temp_dir(|| {
            let id = seed_demo_board();
            let mut app = App::new(Some(id)).unwrap();
            press(&mut app, KeyCode::Char('t'));
            let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
            crate::input::handle_input(&mut app, ctrl_u).unwrap();
            for c in format!("x{g}y").chars() {
                press(&mut app, KeyCode::Char(c));
            }
            press(&mut app, KeyCode::Left);
            press(&mut app, KeyCode::Left);
            let (_, under) = render_with_caret(&app, 0);
            assert_eq!(under, *g, "the caret sits on the cluster");
            let (_, before) = render_with_caret(&app, 1);
            assert_eq!(before, "x");
        });
    }
}

/// A title of clusters grows its popup by their drawn width, as
/// `DisplayCol` measures them: every one shows whole, none is cut off.
#[test]
fn the_title_popup_grows_by_drawn_cluster_width() {
    for g in CLUSTERS {
        with_temp_dir(|| {
            let id = seed_demo_board();
            let mut app = App::new(Some(id)).unwrap();
            press(&mut app, KeyCode::Char('t'));
            let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
            crate::input::handle_input(&mut app, ctrl_u).unwrap();
            let title = g.repeat(30);
            crate::input::handle_paste(&mut app, title.clone()).unwrap();
            let buffer = render_to_buffer(&app);
            let popup = popup_titled(&buffer, " Edit Card Title ");
            let want = 50.max(DisplayCol::of(&title).to_u16() + 3);
            assert_eq!(popup.width, want, "{g:?}");
            let shown = row_text(&buffer, popup.y + 1, popup.x + 1..popup.right() - 1);
            assert_eq!(ink(&shown), ink(&title), "{g:?}");
        });
    }
}

/// A line of words `a<g>` per cluster, each wrapping.
fn cluster_lines() -> String {
    CLUSTERS
        .iter()
        .map(|g| vec![format!("a{g}"); 28].join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn snapshot_description_editor_emoji_sequences() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        set_description(&mut app, &cluster_lines());
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        crate::input::handle_input(&mut app, key(KeyCode::Enter)).unwrap();
        crate::input::handle_input(&mut app, key(KeyCode::Char('e'))).unwrap();
        insta::assert_snapshot!(render_to_string_sized(&app, 100, 40));
    });
}

#[test]
fn snapshot_card_detail_emoji_sequences() {
    with_temp_dir(|| {
        let id = seed_demo_board();
        let mut app = App::new(Some(id)).unwrap();
        set_description(&mut app, &cluster_lines());
        let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        crate::input::handle_input(&mut app, enter).unwrap();
        insta::assert_snapshot!(render_to_string_sized(&app, 100, 40));
    });
}
