// TCT patch: grapheme clusters are measured as ratatui draws them, and the cursor never
// stops inside one.
use ratatui::buffer::{Buffer, CellWidth as _};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Widget as _;
use tui_textarea::{CursorMove, TextArea, WrapMode};
use unicode_segmentation::UnicodeSegmentation as _;

/// Clusters whose width differs from the sum of their chars, plus ones that agree.
const CLUSTERS: &[&str] = &[
    "❤\u{fe0f}",                     // VS16: 1 + 0 per char, two cells
    "👍\u{1f3fd}",                   // skin tone: 2 + 2 per char, two cells
    "👨\u{200d}👩\u{200d}👧",        // ZWJ family: 6 per char, two cells
    "🇩🇪",                           // flag: 1 + 1 per char, two cells
    "1\u{fe0f}\u{20e3}",             // keycap: 1 per char, two cells
    "e\u{301}",                      // combining acute: one cell
    "日",                            // wide
    "\u{a0}",                        // NBSP
    "\u{3000}",                      // ideographic space
    "x",
];

fn cluster_starts(line: &str) -> Vec<usize> {
    let mut col = 0;
    let mut starts = vec![0];
    for g in line.graphemes(true) {
        col += g.chars().count();
        starts.push(col);
    }
    starts
}

fn render(ta: &TextArea<'_>, width: u16, height: u16) -> Buffer {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    ta.render(area, &mut buf);
    buf
}

/// Row `y` as drawn: the symbols of the cells not covered by a wide one before them.
fn drawn(buf: &Buffer, y: u16) -> Vec<(u16, String)> {
    let mut out = Vec::new();
    let mut x = 0;
    while x < buf.area.width {
        let cell = &buf[(x, y)];
        out.push((x, cell.symbol().to_string()));
        x += cell.symbol().cell_width().max(1);
    }
    out
}

fn line_of(n: usize) -> String {
    CLUSTERS.iter().cycle().take(n).copied().collect()
}

#[test]
fn forward_and_back_step_over_whole_clusters() {
    let line = line_of(CLUSTERS.len());
    let mut ta = TextArea::from([line.as_str()]);
    let starts = cluster_starts(&line);
    let mut seen = vec![ta.cursor().1];
    while ta.cursor().1 < *starts.last().unwrap() {
        ta.move_cursor(CursorMove::Forward);
        seen.push(ta.cursor().1);
    }
    assert_eq!(seen, starts);
    let mut back = vec![ta.cursor().1];
    while ta.cursor().1 > 0 {
        ta.move_cursor(CursorMove::Back);
        back.push(ta.cursor().1);
    }
    back.reverse();
    assert_eq!(back, starts);
}

#[test]
fn backspace_and_delete_remove_whole_clusters() {
    for g in CLUSTERS {
        let mut ta = TextArea::from([format!("a{g}b")]);
        ta.move_cursor(CursorMove::Forward);
        ta.move_cursor(CursorMove::Forward);
        ta.delete_char();
        assert_eq!(ta.lines(), ["ab"], "backspace {g:?}");
        assert_eq!(ta.cursor(), (0, 1));
        ta.undo();
        assert_eq!(ta.lines(), [format!("a{g}b")], "undo {g:?}");

        let mut ta = TextArea::from([format!("a{g}b")]);
        ta.move_cursor(CursorMove::Forward);
        ta.delete_next_char();
        assert_eq!(ta.lines(), ["ab"], "delete {g:?}");
        assert_eq!(ta.cursor(), (0, 1));
    }
}

#[test]
fn moves_into_a_cluster_land_on_its_edge() {
    let family = "👨\u{200d}👩\u{200d}👧";
    let mut ta = TextArea::from([format!("ab{family}"), format!("{family}cd")]);
    // A jump into the family lands on the edge in the direction it moved.
    ta.move_cursor(CursorMove::Jump(0, 4));
    assert_eq!(ta.cursor(), (0, 7));
    ta.move_cursor(CursorMove::Jump(0, 3));
    assert_eq!(ta.cursor(), (0, 2));
    // Bottom keeps the column, which is inside the family on the next line.
    ta.move_cursor(CursorMove::Jump(0, 2));
    ta.move_cursor(CursorMove::Bottom);
    assert_eq!(ta.cursor(), (1, 5));
    ta.move_cursor(CursorMove::Top);
    assert_eq!(ta.cursor(), (0, 2));
}

#[test]
fn soft_wrap_fits_clusters_and_the_cursor_covers_one() {
    let line = line_of(60);
    for width in [5u16, 8, 13] {
        let mut ta = TextArea::from([line.as_str()]);
        ta.set_wrap_mode(WrapMode::Glyph);
        ta.set_cursor_style(Style::default().add_modifier(Modifier::REVERSED));
        let starts = cluster_starts(&line);
        let clusters: Vec<&str> = line.graphemes(true).collect();
        for (i, _) in clusters.iter().enumerate().step_by(7) {
            ta.move_cursor(CursorMove::Jump(0, starts[i] as u16));
            let buf = render(&ta, width, 40);
            let rows: Vec<Vec<(u16, String)>> = (0..40).map(|y| drawn(&buf, y)).collect();
            // Every cluster is drawn whole and nothing is cut at the right edge.
            let text: String = rows
                .iter()
                .map(|r| r.iter().map(|(_, s)| s.as_str()).collect::<String>())
                .map(|r| r.trim_end_matches(' ').to_string())
                .collect();
            assert_eq!(text, line, "width {width}");
            // The cursor cell holds exactly the cluster under the cursor.
            let cursor: Vec<String> = (0..40)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .filter(|&p| buf[p].modifier.contains(Modifier::REVERSED))
                .map(|p| buf[p].symbol().to_string())
                .collect();
            assert_eq!(cursor.first().map(String::as_str), Some(clusters[i]), "width {width}");
        }
    }
}

#[cfg(feature = "search")]
#[test]
fn a_search_match_inside_a_cluster_does_not_split_it() {
    let family = "👨\u{200d}👩\u{200d}👧";
    let line = format!("a{family}b");
    let plain = render(&TextArea::from([line.as_str()]), 10, 1);
    let mut ta = TextArea::from([line.as_str()]);
    ta.set_search_pattern("👩").unwrap();
    assert!(ta.search_forward(true));
    assert_eq!(ta.cursor(), (0, 6), "forward past the cluster the match is in");
    assert!(ta.search_back(false));
    assert_eq!(ta.cursor(), (0, 1), "back onto its start");
    let searched = render(&ta, 10, 1);
    let symbols = |b: &Buffer| drawn(b, 0).into_iter().map(|(_, s)| s).collect::<Vec<_>>();
    assert_eq!(symbols(&searched), symbols(&plain));
}

#[test]
fn tab_stops_count_clusters_as_drawn() {
    let mut ta = TextArea::from(["❤\u{fe0f}"]);
    ta.set_tab_length(4);
    ta.move_cursor(CursorMove::End);
    ta.insert_tab();
    // ❤️ takes two cells, so the stop at 4 is two spaces away (per char it was three).
    assert_eq!(ta.lines(), ["❤\u{fe0f}  "]);
}
