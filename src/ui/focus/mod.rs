//! Focus mode (ADR-0039): a card's description full screen — edited (the
//! focus editor) or read (the focus view). No board, no frame: a title row,
//! the text column centered at the detail popup's width, two dimmed fringe
//! rows above and below the viewport, a scroll bar, a table of contents and
//! the help hint at the bottom.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::card_detail;
use super::markdown::{self, EditorRows, MarkdownRenderer, WRAP_WIDTH};
use crate::app::{App, AppMode};
use crate::focus::{FocusView, ViewLayout, ViewOutline};
use crate::insert::markdown_editor::MarkdownEditor;
use crate::insert::text_area_input::{CARET_COLS, TEXT_STYLE};
use crate::model::id::CardId;
use crate::outline::{self, Heading, TocPeek};
use crate::term_caps::Dim;
use crate::text_units::{self, DisplayCol};

pub(super) mod toc;

/// Columns kept free right of the text — the caret column, a gap and the
/// scroll bar's column at the screen's edge — and as many on the left, so
/// the text stays centered.
const SIDE: u16 = 3;
/// Rows above and below the viewport that show the text beyond it, dimmed.
pub const FRINGE: u16 = 3;
/// The dimming of the fringe rows, from the viewport outwards, for each
/// number of fringe rows: the outermost is always the faintest.
const DIMS: [&[Dim]; 4] = [
    &[],
    &[Dim::Medium],
    &[Dim::Light, Dim::Strong],
    &[Dim::Light, Dim::Medium, Dim::Strong],
];
/// Columns between a pinned outline and the text; its scroll bar takes the
/// middle one.
const TOC_GAP: u16 = 3;
/// The viewport keeps at least this many rows; the fringes shrink first.
const MIN_VIEWPORT: u16 = 3;

/// The full-screen description editor, while it is on screen (also under
/// its discard prompt and its help).
fn editor(app: &App) -> Option<&MarkdownEditor> {
    app.insert
        .as_ref()
        .and_then(|h| h.as_any().downcast_ref::<MarkdownEditor>())
        .filter(|e| e.focus())
        .filter(|_| matches!(app.mode, AppMode::Insert | AppMode::Dialog | AppMode::Help))
}

/// The focus view, while it is the screen (also under its help).
fn view(app: &App) -> Option<&FocusView> {
    let base = match app.mode {
        AppMode::Help => app.previous_mode.as_ref(),
        _ => Some(&app.mode),
    };
    app.focus.as_ref().filter(|_| base == Some(&AppMode::Focus))
}

/// Whether focus mode is the screen; overlays (dialogs, help) go on top.
pub(super) fn active(app: &App) -> bool {
    editor(app).is_some() || view(app).is_some()
}

pub(super) fn render(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(editor) = editor(app) {
        render_editor(frame, area, app, editor);
    } else if let Some(view) = view(app) {
        render_view(frame, area, app, view);
    }
}

/// Where things go: the title and hint rows, the body between them, the
/// text column within it and, when pinned and it fits, the outline.
struct Screen {
    area: Rect,
    title: Option<Rect>,
    hint: Option<Rect>,
    body: Rect,
    /// The text column (without the caret column).
    text: Rect,
    /// The pinned outline's column and width.
    outline: Option<(u16, u16)>,
}

impl Screen {
    /// `outline`: the width of the outline to pin, if any. The text stays
    /// centered when the outline fits left of it; else the two are centered
    /// together, and where even that does not fit, nothing is pinned.
    fn new(area: Rect, description: &str, outline: Option<u16>) -> Self {
        let bars = area.height >= 3;
        let bar = |y| bars.then(|| Rect::new(area.x, y, area.width, 1));
        let title = bar(area.y);
        let hint = bar(area.bottom().saturating_sub(1));
        let skip = u16::from(bars);
        let body = Rect::new(
            area.x,
            area.y + skip,
            area.width,
            area.height.saturating_sub(2 * skip),
        );
        let width = text_width(area.width, description);
        let centered = area.x + (area.width - width) / 2;
        let (x, outline) = match outline {
            Some(w) if centered - area.x > w + TOC_GAP => {
                (centered, Some((centered - TOC_GAP - w, w)))
            }
            Some(w) => {
                // One column margin left, the scroll bar's column right.
                let block = w + TOC_GAP + width + CARET_COLS;
                if area.width >= block + 2 {
                    let left = area.x + 1 + (area.width - 2 - block) / 2;
                    (left + w + TOC_GAP, Some((left, w)))
                } else {
                    (centered, None)
                }
            }
            None => (centered, None),
        };
        Self {
            area,
            title,
            hint,
            text: Rect::new(x, body.y, width, body.height),
            body,
            outline,
        }
    }

    /// Split `height` rows of the body into the viewport and the fringes
    /// around it: `(viewport, fringe)`.
    fn viewport(&self, height: u16, extra_cols: u16) -> (Rect, u16) {
        let fringe = FRINGE.min(height.saturating_sub(MIN_VIEWPORT) / 2);
        let rect = Rect::new(
            self.text.x,
            self.body.y + fringe,
            self.text.width + extra_cols,
            height - 2 * fringe,
        );
        (rect, fringe)
    }

    fn render_title(&self, frame: &mut Frame, title: &str, badge: Option<Span>, accent: Color) {
        let Some(row) = self.title else { return };
        let badge_w = badge
            .as_ref()
            .map_or(0, |b| DisplayCol::of(&b.content).to_u16());
        let room = DisplayCol::from(row.width.saturating_sub(badge_w + 2));
        let title = Span::styled(
            format!(" {} ", text_units::truncate(title, room)),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        );
        frame.render_widget(Paragraph::new(Line::from(title)), row);
        if let Some(badge) = badge {
            let rect = Rect::new(row.right().saturating_sub(badge_w), row.y, badge_w, 1);
            frame.render_widget(Paragraph::new(Line::from(badge)), rect);
        }
    }

    fn render_hint(&self, frame: &mut Frame, wide: &'static str, narrow: &'static str) {
        let Some(row) = self.hint else { return };
        let fits = |t: &str| DisplayCol::of(t).to_u16() <= row.width;
        let text = [wide, narrow].into_iter().find(|t| fits(t)).unwrap_or("");
        // Bottom left, one column in, as the title above (and as the hint
        // on the detail popup's bottom border).
        let row = Rect::new(row.x + 1, row.y, row.width.saturating_sub(1), 1);
        frame.render_widget(
            Paragraph::new(Line::from(text)).style(Style::default().fg(Color::DarkGray)),
            row,
        );
    }

    /// The scroll bar's column: the screen's right edge.
    fn scroll_bar(&self, viewport: Rect) -> Option<Rect> {
        let x = self.area.right().checked_sub(1)?;
        (x >= self.text.right() + CARET_COLS).then(|| Rect::new(x, viewport.y, 1, viewport.height))
    }

    /// The outline: pinned beside the text when that fits ([`Screen::new`]),
    /// else as a panel over the left side when it pops up
    /// ([`TocPeek::pops_up`]).
    fn render_outline(
        &self,
        frame: &mut Frame,
        app: &App,
        (headings, current): (&[Heading], Option<usize>),
        peek: &TocPeek,
        viewport: Rect,
        content_bottom: u16,
    ) {
        if headings.is_empty() {
            return;
        }
        let toc = toc::Toc {
            headings,
            current,
            scroll: &peek.scroll,
            accent: app.accent_color(),
            caps: &app.caps,
        };
        if let Some((x, width)) = self.outline {
            let rect = Rect::new(
                x,
                viewport.y,
                width,
                content_bottom.saturating_sub(viewport.y),
            );
            toc.render_list(frame, rect, Some(x + width + 1));
        } else if peek.pops_up(toc_pinned(app)) {
            let rect = Rect::new(
                self.area.x,
                self.body.y,
                self.area.width,
                content_bottom.saturating_sub(self.body.y),
            );
            toc.render_panel(frame, rect);
        }
    }
}

/// The width of the outline to pin: the board pins it and there is one.
fn pinned_outline(app: &App, headings: &[Heading]) -> Option<u16> {
    (toc_pinned(app) && !headings.is_empty()).then(|| toc::width(headings))
}

/// The text column's width: the read view's wrap width, or the widest table
/// (tables never wrap), within the screen less its sides — the detail
/// popup's rule without its 80 % cap.
fn text_width(width: u16, description: &str) -> u16 {
    let room = width.saturating_sub(2 * SIDE);
    let table = markdown::widest_table_line(description).to_u16();
    WRAP_WIDTH.to_u16().min(room).max(table.min(room))
}

/// The rows of `lines` just outside `viewport` (whose first row is line
/// `top`) over `base` (the editor's text style), dimmed in steps: lightest
/// next to the viewport, faintest outermost.
fn render_fringes(
    frame: &mut Frame,
    app: &App,
    (lines, base): (&[Line], Style),
    top: usize,
    viewport: Rect,
    fringe: u16,
) {
    for (i, &dim) in (1..=fringe).zip(DIMS[usize::from(fringe)]) {
        let above = top.checked_sub(usize::from(i));
        let below = top + usize::from(viewport.height) + usize::from(i) - 1;
        for (line, y) in [
            (above, viewport.y - i),
            (Some(below), viewport.bottom() + i - 1),
        ] {
            if let Some(line) = line.and_then(|l| lines.get(l)) {
                let row = Rect::new(viewport.x, y, viewport.width, 1);
                frame.render_widget(Paragraph::new(line.clone()).style(base), row);
                app.caps.dim(frame.buffer_mut(), row, dim);
            }
        }
    }
}

/// Thumb only, no track: quiet, but shows length and place.
fn render_scroll_bar(frame: &mut Frame, app: &App, track: Option<Rect>, rows: usize, top: usize) {
    let Some(track) = track else { return };
    let viewport = usize::from(track.height);
    if rows <= viewport {
        return;
    }
    let max_top = rows - viewport;
    card_detail::render_scrollbar(
        frame,
        track,
        max_top + 1,
        top.min(max_top),
        Color::DarkGray,
        app.caps.scrollbar_thumb(),
    );
}

fn card_title(app: &App, card: &CardId) -> String {
    app.board()
        .and_then(|b| b.cards.get(card))
        .map(|c| c.title.clone())
        .unwrap_or_default()
}

fn toc_pinned(app: &App) -> bool {
    app.board().is_some_and(|b| b.meta.toc_pinned)
}

fn render_editor(frame: &mut Frame, area: Rect, app: &App, editor: &MarkdownEditor) {
    debug_assert!(
        editor.highlights_are_current(),
        "syntax highlights are stale"
    );
    let accent = app.accent_color();
    let textarea = &editor.input.textarea;
    let buffer = textarea.lines();
    let headings = editor.headings();
    let screen = Screen::new(area, &buffer.join("\n"), pinned_outline(app, &headings));
    let badge = editor.paste_mode().then(|| {
        Span::styled(
            " PASTE MODE ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
    });
    screen.render_title(frame, &card_title(app, &editor.card_id), badge, accent);
    screen.render_hint(frame, "F1 / Ctrl+H:help", "F1:help");

    // The find bar docks at the bottom of the body when the viewport keeps
    // two rows beside it, as in the popup.
    let find = editor.find_state();
    let bar_h = find.map_or(0, |f| {
        let needed = if f.replace_mode { 3 } else { 2 };
        if screen.body.height >= needed + 2 {
            needed
        } else {
            0
        }
    });
    let content_h = screen.body.height - bar_h;
    let (viewport, fringe) = screen.viewport(content_h, CARET_COLS);
    if viewport.height == 0 || viewport.width == 0 {
        return;
    }

    let rows = EditorRows::new(buffer, DisplayCol::from(screen.text.width), accent);
    if editor.take_scroll_to_cursor() {
        let pos = text_units::Cursor::pos(textarea);
        let byte = pos.col.byte_in(&buffer[pos.row]);
        let row = rows.screen_row(pos.row, byte);
        textarea.set_viewport_top_row(u16::try_from(row).unwrap_or(u16::MAX));
    }
    frame.render_widget(textarea, viewport);
    let top = usize::from(textarea.viewport_top_row());
    render_fringes(frame, app, (&rows.lines, TEXT_STYLE), top, viewport, fringe);
    render_scroll_bar(
        frame,
        app,
        screen.scroll_bar(viewport),
        rows.lines.len(),
        top,
    );

    let heading_rows: Vec<usize> = headings.iter().map(|h| h.row).collect();
    let current = outline::current(&heading_rows, editor.cursor_row());
    screen.render_outline(
        frame,
        app,
        (&headings, current),
        editor.toc(),
        viewport,
        screen.body.y + content_h,
    );

    if let Some(find) = find
        && bar_h > 0
    {
        let bar = Rect::new(
            screen.text.x,
            screen.body.y + content_h,
            screen.text.width + CARET_COLS,
            bar_h,
        );
        card_detail::render_find_bar(
            frame,
            bar,
            find,
            matches!(app.mode, AppMode::Insert),
            accent,
        );
    }
}

fn render_view(frame: &mut Frame, area: Rect, app: &App, view: &FocusView) {
    let accent = app.accent_color();
    let description = app
        .focus_card()
        .map(|c| c.description.clone())
        .unwrap_or_default();
    let width = DisplayCol::from(text_width(area.width, &description));
    let outline = ViewOutline::of(&description, width);
    let screen = Screen::new(area, &description, pinned_outline(app, &outline.headings));
    screen.render_title(frame, &card_title(app, view.card()), None, accent);
    screen.render_hint(frame, "?:help", "?:help");
    let (viewport, fringe) = screen.viewport(screen.body.height, 0);
    if viewport.height == 0 || viewport.width == 0 {
        return;
    }

    let lines: Vec<Line> = if description.is_empty() {
        vec![Line::styled(
            "(no description)",
            Style::default().fg(Color::DarkGray),
        )]
    } else {
        MarkdownRenderer::new(&description, width, accent)
            .render()
            .lines()
            .to_vec()
    };
    view.layout.set(ViewLayout {
        width,
        viewport: usize::from(viewport.height),
        rows: lines.len(),
    });
    let top = view.top();
    let shown: Vec<Line> = lines
        .iter()
        .skip(top)
        .take(usize::from(viewport.height))
        .cloned()
        .collect();
    frame.render_widget(Paragraph::new(shown), viewport);
    render_fringes(
        frame,
        app,
        (&lines, Style::default()),
        top,
        viewport,
        fringe,
    );
    render_scroll_bar(frame, app, screen.scroll_bar(viewport), lines.len(), top);

    let current = outline::current(&outline.rows, view.reading());
    screen.render_outline(
        frame,
        app,
        (&outline.headings, current),
        &view.toc,
        viewport,
        screen.body.bottom(),
    );
}
