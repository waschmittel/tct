//! Golden-screen tests: render the full UI into a `TestBackend` buffer and
//! snapshot the visible text with `insta`. Catches layout/hint/help drift
//! that unit tests on handlers can't see.
//!
//! Review changed snapshots with `cargo insta review` (or set
//! `INSTA_UPDATE=always` and inspect the diff).
//!
//! Fixture rules: no due dates (rendered relative to today); history
//! timestamps are masked (`timestamp_re`, `dialog_styles::mask_stamps`).

use crate::app::{App, AppMode};
use crate::model::card::{Card, ChecklistItem};
use crate::model::id::BoardId;
use crate::model::label::{Label, LabelColor};
use crate::storage::board_store;
use crate::test_support::with_temp_dir;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

mod board;
mod clusters;
mod detail;
mod dialog_styles;
mod dialogs;
mod editor;
mod focus;
mod help;
mod highlight;
mod line_breaks;
mod line_inputs;
mod markdown;
mod scrolling;

const WIDTH: u16 = 100;

const HEIGHT: u16 = 30;

fn buffer_to_string(buffer: &ratatui::buffer::Buffer) -> String {
    let mut out = String::new();
    for y in 0..buffer.area.height {
        out.push_str(row_text(buffer, y, 0..buffer.area.width).trim_end());
        out.push('\n');
    }
    out
}

/// The cells `xs` of row `y` as a terminal shows them: `None` where the wide
/// char before covers the cell (ratatui resets that cell to a space).
fn shown_cells(
    buffer: &ratatui::buffer::Buffer,
    y: u16,
    xs: std::ops::Range<u16>,
) -> Vec<Option<&ratatui::buffer::Cell>> {
    use ratatui::buffer::CellWidth;
    let mut covered = 0;
    xs.map(|x| {
        if covered > 0 {
            covered -= 1;
            return None;
        }
        let cell = &buffer[(x, y)];
        // As the terminal backend skips cells (`Buffer::diff`).
        covered = cell.cell_width().saturating_sub(1);
        Some(cell)
    })
    .collect()
}

fn row_text(buffer: &ratatui::buffer::Buffer, y: u16, xs: std::ops::Range<u16>) -> String {
    shown_cells(buffer, y, xs)
        .into_iter()
        .flatten()
        .map(|c| c.symbol())
        .collect()
}

/// The text of `area`, each row followed by its style runs (`col..col
/// fg/bg/modifiers`, columns relative to `area`), so colors show in a golden.
fn styled_region(buffer: &ratatui::buffer::Buffer, area: ratatui::layout::Rect) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for y in area.top()..area.bottom() {
        let text = row_text(buffer, y, area.left()..area.right());
        let _ = writeln!(out, "{}", text.trim_end());
        // A cell covered by the wide char before it takes that char's style.
        let mut styles: Vec<CellStyle> = Vec::new();
        for cell in shown_cells(buffer, y, area.left()..area.right()) {
            let style = match cell {
                Some(c) => (c.fg, c.bg, c.modifier),
                None => *styles.last().expect("a covered cell follows a wide char"),
            };
            styles.push(style);
        }
        let runs = style_runs(&styles);
        if !runs.is_empty() {
            let _ = writeln!(out, "    └ {}", runs.join(" | "));
        }
    }
    out
}

type CellStyle = (
    ratatui::style::Color,
    ratatui::style::Color,
    ratatui::style::Modifier,
);

/// `start..end fg:… bg:… MODIFIERS` for every run of equal, non-plain styles.
fn style_runs(styles: &[CellStyle]) -> Vec<String> {
    use ratatui::style::{Color, Modifier};
    use std::fmt::Write;
    let plain: CellStyle = (Color::Reset, Color::Reset, Modifier::empty());
    let mut runs = Vec::new();
    let mut start = 0;
    for run in styles.chunk_by(|a, b| a == b) {
        let (end, (fg, bg, m)) = (start + run.len(), run[0]);
        if run[0] != plain {
            let mut text = format!("{start}..{end}");
            if fg != plain.0 {
                let _ = write!(text, " fg:{fg:?}");
            }
            if bg != plain.1 {
                let _ = write!(text, " bg:{bg:?}");
            }
            if !m.is_empty() {
                let _ = write!(text, " {m:?}");
            }
            runs.push(text);
        }
        start = end;
    }
    runs
}

/// The card detail popup (read view or editor) of the demo card "Fix login
/// flow": from the `┌` of its title row to the `┘` below.
fn popup_area(buffer: &ratatui::buffer::Buffer) -> ratatui::layout::Rect {
    popup_titled(buffer, " Fix login flow")
}

/// The popup whose top border starts with `┌` + `title`: from that `┌` to
/// the `┘` below the `┐` that ends the row.
fn popup_titled(buffer: &ratatui::buffer::Buffer, title: &str) -> ratatui::layout::Rect {
    let rows: Vec<Vec<&str>> = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect();
    let (top, left) = (0..rows.len())
        .find_map(|y| {
            let x = (0..rows[y].len())
                .find(|&x| rows[y][x] == "┌" && rows[y][x + 1..].concat().starts_with(title))?;
            Some((y, x))
        })
        .unwrap_or_else(|| panic!("no popup titled {title:?}"));
    let right = (left..rows[top].len())
        .find(|&x| rows[top][x] == "┐")
        .unwrap();
    let bottom = (top..rows.len()).find(|&y| rows[y][right] == "┘").unwrap();
    ratatui::layout::Rect::new(
        left as u16,
        top as u16,
        (right - left + 1) as u16,
        (bottom - top + 1) as u16,
    )
}

/// Every color inside `area` is one the tier can show.
fn assert_colors_in(
    buffer: &ratatui::buffer::Buffer,
    area: ratatui::layout::Rect,
    allowed: impl Fn(ratatui::style::Color) -> bool,
) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let c = &buffer[(x, y)];
            for color in [c.fg, c.bg] {
                assert!(allowed(color), "{color:?} at ({x}, {y})");
            }
        }
    }
}

fn ansi256() -> crate::term_caps::TermCaps {
    crate::term_caps::TermCaps {
        color: crate::term_caps::ColorSupport::Ansi256,
        ..crate::term_caps::TermCaps::full()
    }
}

fn ansi16(color: ratatui::style::Color) -> bool {
    use ratatui::style::Color;
    !matches!(color, Color::Rgb(..) | Color::Indexed(_))
}

fn no_rgb(color: ratatui::style::Color) -> bool {
    !matches!(color, ratatui::style::Color::Rgb(..))
}

fn render_to_buffer(app: &App) -> ratatui::buffer::Buffer {
    render_to_buffer_sized(app, WIDTH, HEIGHT)
}

fn render_to_buffer_sized(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::ui::render(frame, app))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn render_to_string(app: &App) -> String {
    render_to_string_sized(app, WIDTH, HEIGHT)
}

/// The screen and the symbol just left of the terminal cursor (`width`
/// columns wide): where a caret behind typed text must sit.
fn render_with_caret(app: &App, width: u16) -> (String, String) {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    terminal
        .draw(|frame| crate::ui::render(frame, app))
        .unwrap();
    let at = terminal.get_cursor_position().unwrap();
    let buffer = terminal.backend().buffer();
    let before = buffer[(at.x - width, at.y)].symbol().to_string();
    (buffer_to_string(buffer), before)
}

fn render_to_string_sized(app: &App, width: u16, height: u16) -> String {
    buffer_to_string(&render_to_buffer_sized(app, width, height))
}

/// Matches the absolute timestamps the history dialog shows, so goldens can
/// mask them.
fn timestamp_re() -> regex::Regex {
    regex::Regex::new(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}(:\d{2})?").unwrap()
}

fn press(app: &mut App, code: KeyCode) {
    crate::input::handle_input(app, KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
    let _ = render_to_string(app);
}

/// Seed a deterministic demo board: two lists, cards with labels,
/// checklist, and description. No due dates (relative rendering).
fn seed_demo_board() -> BoardId {
    let mut meta = crate::model::board::BoardMeta::new("Demo".into());
    let label = Label::new("bug".into(), LabelColor::Red);
    let label_id = label.id.clone();
    meta.labels.push(label);
    // Create the board dir before any card/list writes land in it.
    board_store::save_board(&meta).unwrap();

    let todo = crate::test_support::add_list(&mut meta, "To Do");
    let done = crate::test_support::add_list(&mut meta, "Done");

    let mut c1 = Card::new("Fix login flow".into());
    c1.description = "Token expires too early.\n\n- check refresh\n- add test".into();
    c1.label_ids.push(label_id);
    c1.checklist = vec![
        ChecklistItem {
            text: "Reproduce".into(),
            completed: true,
        },
        ChecklistItem {
            text: "Write failing test".into(),
            completed: false,
        },
        ChecklistItem {
            text: "Fix".into(),
            completed: false,
        },
    ];
    let c2 = Card::new("Redesign dashboard".into());
    let c3 = Card::new("Ship release notes".into());

    crate::test_support::put_cards(&meta.id, &todo, &mut [c1, c2]);
    crate::test_support::put_cards(&meta.id, &done, &mut [c3]);
    meta.id
}

fn seed_selector_boards() {
    for (idx, name) in ["Alpha", "Beta"].iter().enumerate() {
        let mut meta = crate::model::board::BoardMeta::new((*name).into());
        meta.position = (idx + 1) as f64;
        board_store::save_board(&meta).unwrap();
    }
}

fn set_long_description(app: &mut App) {
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    let card = board.cards.get_mut(&card_id).unwrap();
    card.description = (1..=40)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
}

/// Give the selected card enough labels to wrap across several lines.
fn add_many_labels(app: &mut App) {
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    let mut ids = Vec::new();
    for name in [
        "frontend",
        "backend",
        "urgent",
        "blocked",
        "needs-review",
        "good first issue", // spaces: must wrap as one unit
        "documentation",
        "performance",
    ] {
        let label = Label::new(name.into(), LabelColor::Red);
        ids.push(label.id.clone());
        board.meta.labels.push(label);
    }
    let card = board.cards.get_mut(&card_id).unwrap();
    card.label_ids.extend(ids);
}

fn set_long_checklist(app: &mut App) {
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    let card = board.cards.get_mut(&card_id).unwrap();
    card.checklist = (1..=12)
        .map(|i| ChecklistItem {
            text: format!("Checklist step {i:02} of the workflow"),
            completed: i % 2 == 0,
        })
        .collect();
}

const TABLE_DESCRIPTION: &str = "Plan:\n\n| Item | Qty | Note |\n|:-|-:|:-:|\n| Apples | 3 | fresh |\n| **Pears** | 12 | `ripe` |";

/// Make the selected card's description `text`.
fn set_description(app: &mut App, text: &str) {
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    board.cards.get_mut(&card_id).unwrap().description = text.into();
}

const FOOTNOTE_DESCRIPTION: &str = "A simple footnote[^1] and a named one[^my-note].\n\n[^1]: My reference.\n[^my-note]: Two lines.  \nThis is the second line.";

fn set_long_history(app: &mut App) {
    use crate::model::card::HistoryField;
    let board = app.board_mut().unwrap();
    let card_id = board.current_card_id().cloned().unwrap();
    let card = board.cards.get_mut(&card_id).unwrap();
    let old_desc = (1..=25)
        .map(|i| format!("old line {i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let new_desc = (1..=25)
        .map(|i| format!("new line {i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    card.log_change(
        HistoryField::Description,
        "Update description",
        Some(old_desc),
        Some(new_desc),
    );
}

fn seed_board_with_multiple_labels() -> BoardId {
    let mut meta = crate::model::board::BoardMeta::new("Labeled".into());
    let l_bug = Label::new("bug".into(), LabelColor::Red);
    let l_feat = Label::new("feature".into(), LabelColor::Green);
    let l_docs = Label::new("docs".into(), LabelColor::Blue);
    let l_urg = Label::new("urgent".into(), LabelColor::Yellow);
    let bug_id = l_bug.id.clone();
    let urg_id = l_urg.id.clone();
    meta.labels.extend([l_bug, l_feat, l_docs, l_urg]);
    board_store::save_board(&meta).unwrap();

    let todo = crate::test_support::add_list(&mut meta, "To Do");
    let mut c1 = Card::new("Implement authentication".into());
    c1.description = "Add OAuth2 and session handling.".into();
    c1.label_ids = vec![bug_id, urg_id];
    let c2 = Card::new("Write documentation".into());

    crate::test_support::put_cards(&meta.id, &todo, &mut [c1, c2]);
    meta.id
}

fn seed_long_list_board() -> BoardId {
    let mut meta = crate::model::board::BoardMeta::new("Long".into());
    board_store::save_board(&meta).unwrap();
    let list = crate::test_support::add_list(&mut meta, "Backlog");
    let mut cards: Vec<Card> = (1..=12)
        .map(|i| Card::new(format!("Card {i:02}")))
        .collect();
    crate::test_support::put_cards(&meta.id, &list, &mut cards);
    meta.id
}

fn thumb_rows(text: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains('▌'))
        .map(|(y, _)| y)
        .collect()
}

/// The export dialog browsing a fixed folder: the typed path is relative to
/// the dialog's cwd (a temp dir), so nothing machine-specific is rendered.
fn export_dialog_screen(language: &str) -> String {
    use crate::dialog::Dialog;
    use crate::dialog::export_pdf::ExportPdf;
    use crate::export::Theme;
    use crate::model::id::CardId;

    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("notes")).unwrap();
    for name in ["report.pdf", "todo.txt"] {
        std::fs::write(tmp.path().join(name), "").unwrap();
    }
    let mut dialog = ExportPdf::new(
        CardId::generate(),
        "Quarterly plan".into(),
        language.into(),
        Theme::Mono,
        tmp.path(),
        tmp.path().to_path_buf(),
    );
    let key = |code| KeyEvent::new(code, KeyModifiers::empty());
    for _ in 0..tmp.path().as_os_str().len() + 2 {
        dialog.handle_key(key(KeyCode::Backspace), None);
    }
    for c in "./".chars() {
        dialog.handle_key(key(KeyCode::Char(c)), None);
    }
    let mut terminal = Terminal::new(TestBackend::new(90, 16)).unwrap();
    terminal
        .draw(|f| dialog.render(f, f.area(), None, ratatui::style::Color::Cyan))
        .unwrap();
    buffer_to_string(terminal.backend().buffer())
}
