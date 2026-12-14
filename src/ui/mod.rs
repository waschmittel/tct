pub mod board_selector;
pub mod board_view;
pub mod card_detail;
pub mod dialog;
mod fit;
mod focus;
pub mod markdown;
pub mod search_bar;
#[cfg(test)]
mod snapshot_tests;
pub mod status_bar;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::app::{App, AppMode};
use crate::dialog::{DialogBackground, DialogHelp};
use crate::input::keymap::{self, Binding};
use crate::insert::date_picker::DatePicker;
use crate::insert::markdown_editor::MarkdownEditor;
use crate::insert::{InsertHandler, InsertSurface};
use crate::text_units::{self, DisplayCol};

/// Resolve the surface of the currently active `InsertHandler`, if any.
fn insert_surface(app: &App) -> Option<InsertSurface> {
    app.insert.as_ref().map(|h| h.surface())
}

/// Whether the active dialog was opened from the card detail: its return
/// mode is the detail, or it sits over a live card-detail insert (the
/// discard prompt over the description editor).
fn dialog_over_card_detail(app: &App) -> bool {
    matches!(app.previous_mode, Some(AppMode::CardDetail))
        || matches!(insert_surface(app), Some(InsertSurface::CardDetail))
}

/// Whether the active insert handler is a `T` (the date picker, the
/// description editor, …).
fn insert_is<T: 'static>(app: &App) -> bool {
    app.insert.as_ref().is_some_and(|h| h.as_any().is::<T>())
}

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();

    if focus::active(app) {
        // Focus mode is the whole screen; a dialog or help pops over it.
        focus::render(frame, area, app);
        if app.dialog.is_some() && matches!(app.mode, AppMode::Dialog | AppMode::Help) {
            dialog::render(frame, area, app);
        }
        if matches!(app.mode, AppMode::Help) {
            render_help(frame, area, app);
        }
    } else {
        render_views(frame, area, app);
    }

    // 3. Transient status toast, top-right, above everything. The top row
    // is free on both surfaces (popups start at y >= 1); in focus mode it
    // covers the title's end for a while.
    render_status_toast(frame, area, app);

    // 4. Degrade the finished frame to the terminal's color support. Style
    // sites stay tier-unaware; only styles whose quantized form would be
    // unusable consult `app.caps` directly (e.g. the selection background).
    app.caps.adapt_buffer(frame.buffer_mut());
}

/// The board selector or board view with the overlays over it.
fn render_views(frame: &mut Frame, area: Rect, app: &App) {
    // 1. The base layer: the board selector or the board view.
    let effective_mode = if let AppMode::Help = app.mode {
        app.previous_mode.as_ref().unwrap_or(&app.mode)
    } else {
        &app.mode
    };
    let dialog_over_selector = matches!(app.mode, AppMode::Dialog)
        && app
            .dialog
            .as_ref()
            .is_some_and(|d| matches!(d.background(), DialogBackground::BoardSelector));
    let insert_over_selector = matches!(app.mode, AppMode::Insert)
        && matches!(insert_surface(app), Some(InsertSurface::BoardSelector));
    let selector_base = app.editor.is_none()
        || matches!(effective_mode, AppMode::BoardSelector)
        || dialog_over_selector
        || insert_over_selector;
    if selector_base {
        board_selector::render(frame, area, app);
    } else {
        board_view::render(frame, area, app);
    }

    // 2. Overlays.
    match app.mode {
        AppMode::Help => {
            // Help pops over whatever it was opened from: the card detail
            // (directly, over its editor, or under a dialog) and a live
            // dialog stay visible underneath.
            if matches!(effective_mode, AppMode::CardDetail) || dialog_over_card_detail(app) {
                card_detail::render(frame, area, app);
            }
            if app.dialog.is_some() {
                dialog::render(frame, area, app);
            }
            render_help(frame, area, app);
        }
        AppMode::Command => search_bar::render(frame, area, app),
        AppMode::CardDetail => card_detail::render(frame, area, app),
        AppMode::Insert => {
            // Card-detail inserts are drawn inside the detail popup; board
            // view and selector inserts by those views (they consult
            // `app.insert` themselves).
            if matches!(insert_surface(app), Some(InsertSurface::CardDetail)) {
                card_detail::render(frame, area, app);
            }
        }
        AppMode::Dialog => {
            // A dialog opened from the card detail pops over it, like the
            // date picker does.
            if dialog_over_card_detail(app) && !dialog_over_selector {
                card_detail::render(frame, area, app);
            }
            dialog::render(frame, area, app);
        }
        // Drawn by `focus` whenever it is open.
        AppMode::BoardSelector | AppMode::Normal | AppMode::Focus => {}
    }
}

/// The popup of an insert handler drawn over a view: the date picker,
/// centered in `picker_area`, or a line editor's input popup, centered in
/// `area` and `base_width` columns wide unless its text needs more
/// ([`fit::fit_width`]).
fn render_insert_popup(
    frame: &mut Frame,
    area: Rect,
    picker_area: Rect,
    handler: &dyn InsertHandler,
    base_width: u16,
    accent: Color,
) {
    if let Some(picker) = handler.as_any().downcast_ref::<DatePicker>() {
        widgets::date_picker::render(
            frame,
            picker_area,
            &picker.buffer,
            picker.cursor,
            picker.picker_date,
            accent,
        );
    } else if let (Some(text), Some(cursor)) = (handler.line_buffer(), handler.line_cursor()) {
        widgets::text_field::render_popup(
            frame,
            area,
            base_width,
            handler.title(),
            text,
            cursor,
            accent,
        );
    }
}

/// Yellow toast with the active status message in the top-right corner.
/// Truncated with a trailing ellipsis if wider than the frame.
fn render_status_toast(frame: &mut Frame, area: Rect, app: &App) {
    const MIN_WIDTH: u16 = 5;
    let Some((msg, _)) = &app.status_message else {
        return;
    };
    if area.width < MIN_WIDTH || area.height < 1 {
        return;
    }
    // One space of padding on either side of the text.
    let text = text_units::truncate(msg, DisplayCol::from(area.width - 2));
    let width = DisplayCol::of(&text).to_u16() + 2;
    let rect = Rect::new(area.x + area.width - width, area.y, width, 1);
    let toast = Paragraph::new(Span::styled(
        format!(" {text} "),
        Style::default().fg(Color::Yellow),
    ));
    frame.render_widget(toast, rect);
}

/// Rows of a help section: (keys, what they do).
type HelpRows = Vec<(&'static str, &'static str)>;
/// A titled block of rows on a help page.
type HelpSection = (&'static str, HelpRows);
/// A help section written out here: the keys of an insert handler, which
/// has no keymap table.
pub(crate) type FixedSection = (&'static str, &'static [(&'static str, &'static str)]);

pub(crate) const DESCRIPTION_EDITOR_LEFT: &[FixedSection] = &[
    (
        "Edit",
        &[
            ("ctrl+s / ctrl+w", "save / save and close"),
            ("esc / ctrl+q", "cancel"),
            ("ctrl+z / ctrl+y", "undo / redo"),
            ("ctrl+c / x / v", "copy / cut / paste"),
            ("ctrl+ins", "copy"),
            ("shift+del / ins", "cut / paste"),
            ("shift+←↑↓→", "select text"),
            ("enter (in a list)", "auto-continue list"),
            ("tab / shift+tab", "nest / un-nest list"),
        ],
    ),
    (
        "Format",
        &[
            ("ctrl+b / ctrl+e", "toggle bold / italic"),
            ("ctrl+k", "inline code (`text`)"),
            ("ctrl+l", "insert list item (- )"),
            ("ctrl+n", "footnote / jump back"),
            ("ctrl+n (selected)", "name it after the text"),
            ("ctrl+p", "toggle paste mode"),
        ],
    ),
    (
        "Find & Replace",
        &[
            ("ctrl+f / ctrl+r", "find / find & replace"),
            ("f3 / shift+f3", "next / previous match"),
            ("↓ / ↑ (in bar)", "next / previous match"),
            ("tab / shift+tab", "cycle fields & chips"),
            ("enter / space", "next / replace / toggle"),
            ("alt+c / x / a", "case / regex / replace all"),
        ],
    ),
];

pub(crate) const DESCRIPTION_EDITOR_RIGHT: &[FixedSection] = &[
    (
        "Tables",
        &[
            ("tab / shift+tab", "next/previous cell"),
            ("enter", "row below / leave"),
            ("alt+←↑↓→", "swap column / row"),
            ("alt+shift+→ / ↓", "add column / row"),
            ("alt+shift+← / ↑", "delete column / row"),
            ("alt+a / ctrl+t, a", "cycle alignment"),
            ("ctrl+t", "insert table"),
            ("ctrl+t, r c / R C", "add row / col (before)"),
            ("ctrl+t, x X / T", "del row / col / table"),
            ("ctrl+t, ←↑↓→", "swap row / column"),
            ("ctrl+t, t", "transpose matrix"),
        ],
    ),
    (
        "Headings",
        &[
            ("pgup / pgdn", "prev / next heading"),
            ("shift+pgup / pgdn", "select to heading"),
            ("ctrl+pgup / pgdn", "scroll a page"),
            ("ctrl+o", "outline (full screen)"),
            ("f2 / ctrl+o, t", "pin outline"),
        ],
    ),
    (
        "Alerts (in a quote)",
        &[
            ("ctrl+g, n t i", "note / tip / important"),
            ("ctrl+g, c w", "caution / warning"),
            ("ctrl+g, x", "plain quote again"),
        ],
    ),
];

/// The focus view's Find bar: the editor's bar without Replace.
const FOCUS_VIEW_FIND_BAR: &[(&str, &str)] = &[
    ("enter / ↓ / ↑ (in bar)", "next / previous match"),
    ("tab / shift+tab", "cycle query & chips"),
    ("alt+c / alt+x", "case / regex"),
    ("esc (in bar)", "close, keep matches"),
];

const DATE_PICKER_LEFT: &[FixedSection] = &[(
    "Calendar",
    &[
        ("← / →", "previous/next day"),
        ("↑ / ↓", "previous/next week"),
        ("pgup / pgdn", "previous/next month"),
        ("shift+pgup/pgdn", "previous/next year"),
        (", / .", "previous/next year"),
        ("home / end", "first/last of month"),
        ("t", "today"),
    ],
)];

const DATE_PICKER_RIGHT: &[FixedSection] = &[
    (
        "Input",
        &[
            ("0-9 / -", "type date (YYYY-MM-DD)"),
            ("ctrl+u", "clear (remove due date)"),
        ],
    ),
    ("File", &[("enter", "save"), ("esc", "cancel")]),
];

/// Which help page the overlay shows, by what it was opened from.
enum HelpPage {
    /// `?` inside a dialog (`Follow::Help`): the dialog's own rows.
    Dialog(DialogHelp),
    DescriptionEditor,
    DatePicker,
    CardDetail,
    BoardSelector,
    BoardView,
    FocusView,
}

impl HelpPage {
    fn of(app: &App) -> Self {
        // A dialog takes precedence over the insert handler it may sit on:
        // the discard prompt over the editor shows its own page.
        if let Some(help) = app.dialog.as_ref().and_then(|d| d.help()) {
            return Self::Dialog(help);
        }
        if insert_is::<MarkdownEditor>(app) {
            return Self::DescriptionEditor;
        }
        if insert_is::<DatePicker>(app) {
            return Self::DatePicker;
        }
        // Help records the base mode it was opened from as its return target.
        match app.previous_mode.as_ref().unwrap_or(&app.mode) {
            AppMode::CardDetail => Self::CardDetail,
            AppMode::Focus => Self::FocusView,
            _ if app.editor.is_none() => Self::BoardSelector,
            AppMode::BoardSelector => Self::BoardSelector,
            _ => Self::BoardView,
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Dialog(help) => help.title,
            Self::DescriptionEditor => " Help — Description Editor ",
            Self::DatePicker => " Help — Due Date ",
            Self::CardDetail => " Help — Card Detail ",
            Self::BoardSelector => " Help — Board Selector ",
            Self::BoardView => " Help — Board View ",
            Self::FocusView => " Help — Focus View ",
        }
    }

    /// The sections of the left and the right column (no right sections:
    /// a one-column page).
    fn columns(self) -> (Vec<HelpSection>, Vec<HelpSection>) {
        match self {
            Self::Dialog(help) => (vec![("Keys", help.rows)], vec![]),
            Self::DescriptionEditor => (
                fixed(DESCRIPTION_EDITOR_LEFT),
                fixed(DESCRIPTION_EDITOR_RIGHT),
            ),
            Self::DatePicker => (fixed(DATE_PICKER_LEFT), fixed(DATE_PICKER_RIGHT)),
            Self::CardDetail => {
                let map = crate::input::card_detail_input::KEYMAP;
                (
                    keymap_sections(map, &["Card", "Checklist"]),
                    keymap_sections(map, &["Labels & Due", "View", "App"]),
                )
            }
            Self::BoardSelector => {
                let map = crate::input::board_selector_input::KEYMAP;
                (
                    keymap_sections(map, &["Navigation"]),
                    keymap_sections(map, &["Actions", "App"]),
                )
            }
            Self::FocusView => {
                let map = crate::input::focus_input::KEYMAP;
                let mut left = keymap_sections(map, &["Read", "Find"]);
                // The bar's own keys, which no keymap holds.
                left[1].1.extend_from_slice(FOCUS_VIEW_FIND_BAR);
                (left, keymap_sections(map, &["Headings", "App"]))
            }
            Self::BoardView => {
                let map = crate::input::normal::KEYMAP;
                (
                    keymap_sections(map, &["Navigation", "Card", "Move"]),
                    keymap_sections(
                        map,
                        &["Lists", "Search & Filter", "Labels & Due", "View", "App"],
                    ),
                )
            }
        }
    }
}

fn fixed(sections: &[FixedSection]) -> Vec<HelpSection> {
    sections
        .iter()
        .map(|&(title, rows)| (title, rows.to_vec()))
        .collect()
}

fn keymap_sections<A: Copy>(map: &[Binding<A>], sections: &[&'static str]) -> Vec<HelpSection> {
    sections
        .iter()
        .map(|&s| (s, keymap::help_rows(map, s)))
        .collect()
}

/// Margin inside the help popup's left and right borders.
const HELP_MARGIN: usize = 2;
/// Gap between the two columns of a help page.
const HELP_COLUMN_GAP: usize = 4;
/// Gap between a row's keys and its description.
const HELP_KEY_GAP: &str = "  ";
const HELP_FOOTER: &str = " Esc:close ";

fn widest<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    texts.map(|t| t.chars().count()).max().unwrap_or(0)
}

/// A help column's key width and total width: longest key + gap + longest
/// description, or the longest section title if that is wider.
fn column_metrics(sections: &[HelpSection]) -> (usize, usize) {
    let rows = || sections.iter().flat_map(|(_, rows)| rows);
    let key_w = widest(rows().map(|(key, _)| *key));
    let desc_w = widest(rows().map(|(_, desc)| *desc));
    let title_w = widest(sections.iter().map(|(title, _)| *title));
    (key_w, (key_w + HELP_KEY_GAP.len() + desc_w).max(title_w))
}

/// One help column: centered section titles, blank-line separated, over
/// right-aligned keys and their descriptions.
fn column_lines(sections: &[HelpSection], key_w: usize, accent: Color) -> Vec<Line<'static>> {
    let title_style = Style::default().fg(accent).add_modifier(Modifier::BOLD);
    let mut lines = Vec::new();
    for (i, (title, rows)) in sections.iter().enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::from(Span::styled(*title, title_style)).centered());
        for &(key, action) in rows {
            lines.push(Line::from(vec![
                Span::styled(format!("{key:>key_w$}"), Style::default().fg(Color::Yellow)),
                Span::raw(HELP_KEY_GAP),
                Span::raw(action),
            ]));
        }
    }
    lines
}

/// `lines` without their blank separator lines when they exceed `room`.
fn compact(lines: Vec<Line<'static>>, room: usize) -> Vec<Line<'static>> {
    if lines.len() <= room {
        return lines;
    }
    lines
        .into_iter()
        .filter(|l| l.spans.iter().any(|s| !s.content.is_empty()))
        .collect()
}

fn render_help(frame: &mut Frame, area: Rect, app: &App) {
    let accent = app.accent_color();
    let page = HelpPage::of(app);
    let title = page.title();
    let (left_sections, right_sections) = page.columns();
    let two_columns = !right_sections.is_empty();

    let (left_key_w, left_w) = column_metrics(&left_sections);
    let (right_key_w, right_w) = column_metrics(&right_sections);
    // A column taller than the screen allows drops its blank lines between
    // sections first (the popup keeps two rows to the screen's edges).
    let room = usize::from(area.height.saturating_sub(6));
    let left = compact(column_lines(&left_sections, left_key_w, accent), room);
    let right = compact(column_lines(&right_sections, right_key_w, accent), room);

    // The popup hugs its content, widened if needed for the title or the
    // bottom border text.
    let content_w = if two_columns {
        left_w + HELP_COLUMN_GAP + right_w
    } else {
        left_w
    };
    let inner_w = HELP_MARGIN * 2 + content_w;
    let footer_w = HELP_FOOTER.len() + app.version.chars().count() + 2;
    let width = ((inner_w.max(title.chars().count()).max(footer_w) + 2) as u16)
        .min(area.width.saturating_sub(4))
        .max(20);
    let height = (left.len().max(right.len()) as u16 + 2)
        .min(area.height.saturating_sub(4))
        .max(5);
    let x = (area.width.saturating_sub(width)) / 2;
    let y = (area.height.saturating_sub(height)) / 2;
    let popup = Rect::new(x, y, width, height);

    frame.render_widget(Clear, popup);

    let dim = Style::default().fg(Color::DarkGray);
    let version = Line::from(Span::styled(format!(" {} ", app.version), dim)).right_aligned();
    let block = Block::default()
        .title(title)
        .title_bottom(Line::from(Span::styled(HELP_FOOTER, dim)))
        .title_bottom(version)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(accent));
    let content = block.inner(popup).inner(Margin::new(HELP_MARGIN as u16, 0));
    frame.render_widget(block, popup);

    let columns = if two_columns {
        Layout::horizontal([
            Constraint::Fill(left_w as u16),
            Constraint::Fill(right_w as u16),
        ])
        .spacing(HELP_COLUMN_GAP as u16)
        .split(content)
    } else {
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(0)]).split(content)
    };

    frame.render_widget(Paragraph::new(left).wrap(Wrap { trim: false }), columns[0]);
    frame.render_widget(Paragraph::new(right).wrap(Wrap { trim: false }), columns[1]);
}

#[cfg(test)]
mod tests {
    use crate::app::{App, AppMode};
    use crate::insert::InsertSurface;

    /// Every section used by a keymap must be listed in the help layout in
    /// `HelpPage::columns`, otherwise its bindings silently vanish from the
    /// overlay. Keep these lists in sync with `HelpPage::columns`.
    #[test]
    fn help_layout_covers_all_keymap_sections() {
        fn sections<A: Copy>(map: &[crate::input::keymap::Binding<A>]) -> Vec<&'static str> {
            let mut secs: Vec<&'static str> = Vec::new();
            for b in map {
                if !secs.contains(&b.section) {
                    secs.push(b.section);
                }
            }
            secs
        }

        let layouts: &[(&[&str], Vec<&'static str>)] = &[
            (
                &[
                    "Navigation",
                    "Card",
                    "Move",
                    "Lists",
                    "Search & Filter",
                    "Labels & Due",
                    "View",
                    "App",
                ],
                sections(crate::input::normal::KEYMAP),
            ),
            (
                &["Card", "Checklist", "Labels & Due", "View", "App"],
                sections(crate::input::card_detail_input::KEYMAP),
            ),
            (
                &["Navigation", "Actions", "App"],
                sections(crate::input::board_selector_input::KEYMAP),
            ),
            (
                &["Read", "Find", "Headings", "App"],
                sections(crate::input::focus_input::KEYMAP),
            ),
        ];
        for (layout, used) in layouts {
            for sec in used {
                assert!(
                    layout.contains(sec),
                    "keymap section '{sec}' missing from help layout"
                );
            }
        }
    }

    /// Smoke test: BoardSelector base when no board loaded.
    #[test]
    fn test_render_completeness() {
        crate::test_support::with_temp_dir(|| {
            let mut app = App::new(None).unwrap();
            app.mode = AppMode::Insert;
            // No board loaded → always BoardSelector base.
            assert!(app.editor.is_none());

            // With board loaded, only board-name insert handlers force the
            // selector background; other handlers use the BoardView.
            let board_meta = crate::model::board::BoardMeta::new("Test".into());
            app.editor = Some(crate::board_editor::BoardEditor::from_loaded(
                crate::app::LoadedBoard::new(board_meta, vec![], std::collections::HashMap::new()),
            ));

            // NewBoardName → BoardSelector surface
            app.insert = Some(Box::new(crate::insert::line_editor::NewBoardName::new()));
            assert_eq!(
                app.insert.as_ref().unwrap().surface(),
                InsertSurface::BoardSelector
            );

            // NewCardTitle → BoardView surface
            app.insert = Some(Box::new(crate::insert::line_editor::NewCardTitle::new()));
            assert_eq!(
                app.insert.as_ref().unwrap().surface(),
                InsertSurface::BoardView
            );
        });
    }
}
