//! Line-input popups (titles, names, checklist items) follow the detail
//! popup's width rule for wide tables (`ui::fit`): their base width while the
//! text fits, grown to the text up to the screen, scrolling beyond it.

use super::*;
use crate::text_units::DisplayCol;
use crate::ui::card_detail::popup_rect;
use crate::ui::fit::fit_width;
use ratatui::layout::Rect;

/// Where a line input pops up: how to open it and its title.
#[derive(Clone, Copy, Debug)]
enum Surface {
    /// `t` in the board view: the card title.
    BoardView,
    /// `n` in the board selector: a new board's name.
    BoardSelector,
    /// `a` in the card detail: a new checklist item.
    CardDetail,
}

impl Surface {
    fn title(self) -> &'static str {
        match self {
            Self::BoardView => " Edit Card Title ",
            Self::BoardSelector => " New Board ",
            Self::CardDetail => " New Item ",
        }
    }

    /// The app with this surface's line input open and empty.
    fn open(self) -> App {
        let app = match self {
            Self::BoardSelector => {
                seed_selector_boards();
                let mut app = App::new(None).unwrap();
                press(&mut app, KeyCode::Char('n'));
                app
            }
            Self::BoardView => {
                let mut app = App::new(Some(seed_demo_board())).unwrap();
                press(&mut app, KeyCode::Char('t'));
                let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
                crate::input::handle_input(&mut app, ctrl_u).unwrap();
                app
            }
            Self::CardDetail => {
                let mut app = App::new(Some(seed_demo_board())).unwrap();
                press(&mut app, KeyCode::Enter);
                press(&mut app, KeyCode::Char('a'));
                app
            }
        };
        assert_eq!(app.mode, AppMode::Insert);
        assert_eq!(app.insert.as_ref().unwrap().line_buffer(), Some(""));
        app
    }

    /// The input's width while its text fits, on a `width`-column screen:
    /// the same as before inputs grew.
    fn base(self, app: &App, width: u16, height: u16) -> u16 {
        match self {
            Self::BoardView => 50u16.min(width.saturating_sub(4)),
            Self::BoardSelector => 40u16.min(width.saturating_sub(4)),
            Self::CardDetail => {
                let card = app.board().unwrap().current_card().unwrap();
                let detail = popup_rect(Rect::new(0, 0, width, height), &card.description);
                50u16.min(detail.width.saturating_sub(2))
            }
        }
    }
}

const SURFACES: [Surface; 3] = [
    Surface::BoardView,
    Surface::BoardSelector,
    Surface::CardDetail,
];

/// The app with `surface`'s input holding `text`, pasted.
fn input_with(surface: Surface, text: &str) -> App {
    let mut app = surface.open();
    crate::input::handle_paste(&mut app, text.into()).unwrap();
    assert_eq!(app.insert.as_ref().unwrap().line_buffer(), Some(text));
    app
}

/// Every surface, terminal width and text length: the popup is the detail
/// rule's width, centered, and shows its whole text whenever it fits.
#[test]
fn line_inputs_grow_like_the_detail_popup() {
    const HEIGHT: u16 = 30;
    for surface in SURFACES {
        for width in [30, 48, 60, 100, 140] {
            for len in [0, 10, 37, 38, 47, 48, 60, 90, 95, 96, 200] {
                with_temp_dir(|| {
                    let text = "x".repeat(len);
                    let app = input_with(surface, &text);
                    let buffer = render_to_buffer_sized(&app, width, HEIGHT);
                    let popup = popup_titled(&buffer, surface.title());
                    let base = surface.base(&app, width, HEIGHT);
                    let want = fit_width(base, len as u16 + 3, width);
                    let case = format!("{surface:?}, {width} columns, {len} chars");
                    assert_eq!(popup.width, want, "{case}");
                    assert_eq!(popup.x, (width - want) / 2, "{case}: centered");
                    let shown = row_text(&buffer, popup.y + 1, popup.x + 1..popup.right() - 1);
                    if len + 3 <= usize::from(want) {
                        assert_eq!(shown.trim_end(), text, "{case}: all of it shows");
                    } else {
                        let shown = shown.trim_end();
                        let all_x = !shown.is_empty() && shown.chars().all(|c| c == 'x');
                        assert!(all_x || want < 3, "{case}: it scrolls, {shown:?}");
                    }
                });
            }
        }
    }
}

/// Deleting text shrinks a grown popup back, as deleting a wide table row
/// shrinks the detail popup.
#[test]
fn a_grown_line_input_shrinks_back() {
    with_temp_dir(|| {
        let mut app = input_with(Surface::BoardView, &"x".repeat(70));
        let width = |app: &App| popup_titled(&render_to_buffer(app), " Edit Card Title ").width;
        assert_eq!(width(&app), 73);
        let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        crate::input::handle_input(&mut app, ctrl_u).unwrap();
        assert_eq!(width(&app), 50);
    });
}

/// Wide chars count by columns: the popup grows to the title's 50 columns
/// plus caret and borders, and shows all of it.
#[test]
fn snapshot_title_edit_grows_to_fit() {
    with_temp_dir(|| {
        let title = "日本語のタイトルはとても長くて入力欄には収まらない";
        assert_eq!(DisplayCol::of(title), DisplayCol::new(50));
        let app = input_with(Surface::BoardView, title);
        let (screen, before_caret) = render_with_caret(&app, 2);
        assert_eq!(before_caret, "い");
        let popup = popup_titled(&render_to_buffer(&app), " Edit Card Title ");
        assert_eq!(popup.width, 53);
        insta::assert_snapshot!(screen);
    });
}

/// The board selector's input grows from its base of 40 columns.
#[test]
fn snapshot_board_name_grows_to_fit() {
    with_temp_dir(|| {
        let name = "Quarterly planning for the platform team, Q3 and Q4";
        let app = input_with(Surface::BoardSelector, name);
        insta::assert_snapshot!(render_to_string(&app));
    });
}

/// A checklist item longer than the detail popup is wide outgrows it, up to
/// the screen, as a wide table grows the popup itself.
#[test]
fn snapshot_checklist_item_outgrows_the_detail() {
    with_temp_dir(|| {
        let item = "Check that the export keeps every footnote on the page of its \
                    reference, across page breaks";
        let app = input_with(Surface::CardDetail, item);
        let buffer = render_to_buffer(&app);
        let input = popup_titled(&buffer, " New Item ");
        assert!(input.width > popup_area(&buffer).width);
        let shown = row_text(&buffer, input.y + 1, input.x + 1..input.right() - 1);
        assert_eq!(shown.trim_end(), item, "all of it shows");
        insta::assert_snapshot!(render_to_string(&app));
    });
}
