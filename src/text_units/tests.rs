use tui_textarea::TextArea;

use super::*;

/// Chars whose units differ: ASCII, two-byte (`ä`, U+00A0), wide (CJK,
/// U+3000, emoji), zero-width (combining acute, ZWJ) and a four-byte one.
const ALPHABET: &[char] = &[
    'a', ' ', 'ä', '\u{a0}', '日', '\u{3000}', '😀', '\u{301}', '\u{200d}', '-', '|', '𝄞',
];

/// The parts of emoji sequences and other clusters whose width is not the
/// sum of their chars: VS16, skin tone, ZWJ, regional indicators, keycap,
/// combining acute, halfwidth katakana + sound mark, a control char.
const CLUSTER_ALPHABET: &[char] = &[
    'a',
    ' ',
    '❤',
    '\u{fe0f}',
    '👍',
    '\u{1f3fd}',
    '👨',
    '\u{200d}',
    '👩',
    '🇩',
    '🇪',
    '1',
    '\u{20e3}',
    'e',
    '\u{301}',
    '日',
    '\u{3000}',
    '\u{a0}',
    'ｶ',
    '\u{ff9e}',
    '\u{1}',
    '\t',
];

/// Whole clusters, the corpus the brief names (ADR-0034).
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

/// Deterministic pseudo-random lines over [`ALPHABET`], 0–24 chars.
fn lines(n: usize) -> Vec<String> {
    lines_over(ALPHABET, n)
}

fn cluster_lines(n: usize) -> Vec<String> {
    lines_over(CLUSTER_ALPHABET, n)
}

/// Every test line: both alphabets.
fn all_lines(n: usize) -> Vec<String> {
    let mut all = lines(n);
    all.extend(cluster_lines(n));
    all
}

fn lines_over(alphabet: &[char], n: usize) -> Vec<String> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    (0..n)
        .map(|_| {
            (0..next() % 25)
                .map(|_| alphabet[next() % alphabet.len()])
                .collect()
        })
        .collect()
}

#[test]
fn byte_and_char_columns_round_trip() {
    for line in lines(500) {
        for (at, _) in line.char_indices().chain([(line.len(), ' ')]) {
            let col = CharCol::of_byte(&line, at);
            assert_eq!(col.byte_in(&line), at, "{line:?} byte {at}");
        }
        for n in 0..=line.chars().count() {
            let col = CharCol::new(n);
            assert_eq!(CharCol::of_byte(&line, col.byte_in(&line)), col);
        }
    }
}

#[test]
fn char_columns_past_the_line_end_clamp_to_it() {
    for line in lines(200) {
        let end = CharCol::count(&line);
        assert_eq!((end + CharCol::new(1)).byte_in(&line), line.len());
        assert_eq!(CharCol::new(usize::MAX).byte_in(&line), line.len());
    }
}

#[test]
fn columns_grow_with_the_prefix() {
    for line in lines(300) {
        let mut last = (CharCol::ZERO, DisplayCol::ZERO);
        for (at, c) in line.char_indices() {
            let end = at + c.len_utf8();
            let now = (CharCol::of_byte(&line, end), DisplayCol::of(&line[..end]));
            assert_eq!(now.0, last.0 + CharCol::new(1), "{line:?}");
            assert!(now.1 >= last.1, "{line:?}: width shrank at byte {end}");
            last = now;
        }
        assert_eq!(last.0, CharCol::count(&line));
    }
}

#[test]
fn units_differ_where_they_should() {
    let line = "\u{a0}\u{3000}日e\u{301}x";
    assert_eq!(line.len(), 2 + 3 + 3 + 1 + 2 + 1);
    assert_eq!(CharCol::count(line), CharCol::new(6));
    assert_eq!(DisplayCol::of(line), DisplayCol::new(7));
    assert_eq!(CharCol::indent(line), CharCol::new(2));
    assert_eq!(DisplayCol::indent(line), DisplayCol::new(3));
    assert_eq!(CharCol::indent("   "), CharCol::new(3));
    assert_eq!(DisplayCol::indent(""), DisplayCol::ZERO);
}

#[test]
fn the_fitting_prefix_fits_and_one_more_cluster_does_not() {
    for line in all_lines(300) {
        for budget in (0..12).map(DisplayCol::new) {
            let fit = budget.fitting_prefix(&line);
            assert!(is_cluster_boundary(&line, fit), "{line:?} {budget:?}");
            assert!(
                DisplayCol::of(&line[..fit]) <= budget,
                "{line:?} {budget:?}"
            );
            if fit < line.len() {
                // Zero-width clusters join the prefix, so the next one has width.
                let next = next_cluster(&line, fit);
                assert!(
                    DisplayCol::of(&line[..next]) > budget,
                    "{line:?} {budget:?}"
                );
            }
        }
    }
}

fn is_cluster_boundary(line: &str, at: usize) -> bool {
    at == 0 || at == line.len() || prev_cluster(line, next_cluster(line, at)) == Some(at)
}

/// Splitting at cluster boundaries never changes the width, so cutting a
/// line with `fitting_prefix` (the read view's wrap) keeps every column.
#[test]
fn widths_add_up_over_fitting_prefix_steps() {
    for line in all_lines(300) {
        for budget in (1..8).map(DisplayCol::new) {
            let (mut rest, mut sum, mut steps) = (line.as_str(), DisplayCol::ZERO, 0);
            while !rest.is_empty() {
                let fit = match budget.fitting_prefix(rest) {
                    0 => next_cluster(rest, 0),
                    n => n,
                };
                sum += DisplayCol::of(&rest[..fit]);
                rest = &rest[fit..];
                steps += 1;
                assert!(steps <= line.len(), "no progress on {line:?}");
            }
            assert_eq!(sum, DisplayCol::of(&line), "{line:?} by {budget:?}");
        }
    }
}

/// `DisplayCol::of` is the cells ratatui fills, through both of its text
/// paths: `Buffer::set_stringn` (paragraphs) and `Span::render` (the
/// textarea's lines).
#[test]
fn display_width_is_what_ratatui_draws() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::text::Span;
    use ratatui::widgets::Widget;

    let mut corpus = all_lines(400);
    corpus.extend(CLUSTERS.iter().map(|g| format!("a{g}b{g}{g}")));
    for line in corpus {
        let area = Rect::new(0, 0, 200, 1);
        let mut buf = Buffer::empty(area);
        let (end, _) = buf.set_stringn(0, 0, &line, usize::MAX, ratatui::style::Style::new());
        assert_eq!(DisplayCol::of(&line), DisplayCol::from(end), "{line:?}");

        // A sentinel behind the line (a cluster of its own) lands where the
        // measured width ends.
        let mut buf = Buffer::empty(area);
        Span::raw(format!("{line}|")).render(area, &mut buf);
        let sentinel = (0..200).rposition(|x| buf[(x, 0)].symbol().ends_with('|'));
        assert_eq!(sentinel, Some(DisplayCol::of(&line).get()), "{line:?}");
    }
}

#[test]
fn the_corpus_measures_as_drawn() {
    // Per char these would be 1, 4, 6, 2, 1, 1, 2, 1, 2.
    let widths: Vec<usize> = CLUSTERS.iter().map(|g| DisplayCol::of(g).get()).collect();
    assert_eq!(widths, [2, 2, 2, 2, 2, 1, 2, 1, 2]);
    // Control chars are not drawn (ratatui skips them).
    assert_eq!(DisplayCol::of("a\u{1}b\tc\r\n"), DisplayCol::new(3));
    assert_eq!(DisplayCol::of("\u{1}日\u{85}"), DisplayCol::new(2));
}

#[test]
fn display_columns_saturate_at_u16() {
    assert_eq!(DisplayCol::new(7).to_u16(), 7);
    assert_eq!(DisplayCol::new(70_000).to_u16(), u16::MAX);
    assert_eq!(DisplayCol::from(u16::MAX).get(), 65_535);
}

#[test]
fn arithmetic_stays_in_its_unit() {
    let mut col = CharCol::new(3);
    col += CharCol::new(2);
    col -= CharCol::new(1);
    assert_eq!(col, CharCol::new(4));
    assert_eq!(CharCol::new(1).saturating_sub(col), CharCol::ZERO);
    let sum: DisplayCol = ["日", "a", ""].into_iter().map(DisplayCol::of).sum();
    assert_eq!(sum, DisplayCol::new(3));
    assert!(Pos::new(1, CharCol::ZERO) > Pos::new(0, CharCol::new(9)));
}

#[test]
fn the_textarea_cursor_is_a_char_position() {
    let mut ta = TextArea::from(["日本\u{a0}x", "e\u{301}"]);
    ta.jump(Pos::new(0, CharCol::new(3)));
    assert_eq!(ta.pos(), Pos::new(0, CharCol::new(3)));
    ta.insert_char('!');
    assert_eq!(ta.lines()[0], "日本\u{a0}!x");
    assert_eq!(ta.line_end(0), CharCol::new(5));
    assert_eq!(ta.line_end(1), CharCol::new(2));
    assert_eq!(ta.line_end(2), CharCol::ZERO);
}

#[test]
fn jumps_clamp_to_the_text_and_past_u16() {
    let mut ta = TextArea::from(["a", "b", "c"]);
    // 65_537 as u16 would wrap to row 1.
    ta.jump(Pos::new(65_537, CharCol::new(65_537)));
    assert_eq!(ta.pos(), Pos::new(2, CharCol::new(1)));
    ta.jump(Pos::new(0, CharCol::new(9)));
    assert_eq!(ta.pos(), Pos::new(0, CharCol::new(1)));
}

#[test]
fn jumps_into_a_cluster_land_on_its_edge() {
    let mut ta = TextArea::from(["a❤\u{fe0f}b"]);
    // Forward into ❤️ (chars 1..3): its end; back into it: its start.
    ta.jump(Pos::new(0, CharCol::new(2)));
    assert_eq!(ta.pos(), Pos::new(0, CharCol::new(3)));
    ta.jump(Pos::new(0, CharCol::new(2)));
    assert_eq!(ta.pos(), Pos::new(0, CharCol::new(1)));
}

#[test]
fn deleting_and_selecting_count_chars() {
    let mut ta = TextArea::from(["😀ä", "x"]);
    ta.jump(Pos::line_start(0));
    // 😀, ä, the line break.
    ta.delete_chars(CharCol::new(3));
    assert_eq!(ta.lines(), ["x"]);

    let mut ta = TextArea::from(["a日b", "cd"]);
    ta.jump(Pos::new(1, CharCol::new(1)));
    ta.start_selection();
    ta.jump(Pos::new(0, CharCol::new(1)));
    let sel = (Pos::new(0, CharCol::new(1)), Pos::new(1, CharCol::new(1)));
    assert_eq!(ta.selection(), Some(sel));
    // With a selection, deleting nothing deletes it (as `delete_str` does).
    ta.delete_chars(CharCol::ZERO);
    assert_eq!(ta.lines(), ["ad"]);
}

#[test]
fn highlights_count_bytes() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::{Modifier, Style};
    use ratatui::widgets::Widget;

    let mut ta = TextArea::from(["日本x"]);
    let bold = Style::default().add_modifier(Modifier::BOLD);
    // Bytes 3..6 are "本", the chars 1..2.
    ta.highlight(0, 3..6, bold, 5);
    ta.jump(Pos::new(0, CharCol::new(3)));
    let area = Rect::new(0, 0, 6, 1);
    let mut buf = Buffer::empty(area);
    (&ta).render(area, &mut buf);
    let bold_at = |x| buf[(x, 0)].modifier.contains(Modifier::BOLD);
    assert_eq!([0, 2, 4].map(bold_at), [false, true, false]);
}

#[test]
fn the_caret_stays_in_view_and_the_view_fits() {
    for line in all_lines(300) {
        for width in (0..10).map(DisplayCol::new) {
            let ends = std::iter::successors(Some(0), |&at| {
                (at < line.len()).then(|| next_cluster(&line, at))
            });
            for cursor in ends {
                let (shown, caret) = caret_view(&line, cursor, width);
                assert!(shown.start <= cursor && cursor <= shown.end, "{line:?}");
                assert_eq!(caret, DisplayCol::of(&line[shown.start..cursor]));
                if width == DisplayCol::ZERO {
                    assert!(shown.is_empty());
                    continue;
                }
                assert!(caret < width, "{line:?} {cursor}: {caret:?} in {width:?}");
                assert!(is_cluster_boundary(&line, shown.start), "{line:?}");
                // Scrolled no further than needed: one more cluster would not fit.
                if let Some(before) = prev_cluster(&line, shown.start) {
                    let wider = &line[before..cursor];
                    assert!(DisplayCol::of(wider) >= width, "{line:?} {cursor}");
                }
            }
        }
    }
}

#[test]
fn truncation_fits_and_keeps_what_fits() {
    for line in all_lines(300) {
        for max in (0..12).map(DisplayCol::new) {
            let cut = truncate(&line, max);
            assert!(DisplayCol::of(&cut) <= max, "{line:?} {max:?}: {cut:?}");
            if DisplayCol::of(&line) <= max {
                assert_eq!(cut, line);
            } else if max > DisplayCol::ZERO {
                let kept = cut.strip_suffix('…').expect("cut text ends in …");
                assert!(line.starts_with(kept), "{line:?}: {cut:?}");
            }
        }
    }
    assert_eq!(truncate("日本語", DisplayCol::new(4)), "日…");
    // A cluster is kept whole or dropped whole.
    let family = "👨\u{200d}👩\u{200d}👧";
    assert_eq!(
        truncate(&format!("{family}{family}x"), DisplayCol::new(4)),
        format!("{family}…")
    );
    assert_eq!(
        truncate("❤\u{fe0f}❤\u{fe0f}", DisplayCol::new(3)),
        "❤\u{fe0f}…"
    );
    assert_eq!(truncate("abc", DisplayCol::ZERO), "");
}
