use tui_textarea::TextArea;

use super::*;

/// Chars whose units differ: ASCII, two-byte (`ä`, U+00A0), wide (CJK,
/// U+3000, emoji), zero-width (combining acute, ZWJ) and a four-byte one.
const ALPHABET: &[char] = &[
    'a', ' ', 'ä', '\u{a0}', '日', '\u{3000}', '😀', '\u{301}', '\u{200d}', '-', '|', '𝄞',
];

/// Deterministic pseudo-random lines over [`ALPHABET`], 0–24 chars.
fn lines(n: usize) -> Vec<String> {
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
                .map(|_| ALPHABET[next() % ALPHABET.len()])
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
fn the_fitting_prefix_fits_and_one_more_char_does_not() {
    let per_char = |s: &str| s.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>();
    for line in lines(300) {
        for budget in 0..12 {
            let fit = DisplayCol::new(budget).fitting_prefix(&line);
            assert!(line.is_char_boundary(fit));
            assert!(per_char(&line[..fit]) <= budget, "{line:?} {budget}");
            // For these chars, what ratatui draws is never wider.
            assert!(DisplayCol::of(&line[..fit]) <= DisplayCol::new(budget));
            if let Some(c) = line[fit..].chars().next() {
                // Zero-width chars join the prefix, so the next one has width.
                assert!(per_char(&line[..fit + c.len_utf8()]) > budget, "{line:?}");
            }
        }
    }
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
    for line in lines(300) {
        for width in (0..10).map(DisplayCol::new) {
            let ends = line.char_indices().map(|(i, _)| i).chain([line.len()]);
            for cursor in ends {
                let (shown, caret) = caret_view(&line, cursor, width);
                assert!(shown.start <= cursor && cursor <= shown.end, "{line:?}");
                assert_eq!(caret, DisplayCol::of(&line[shown.start..cursor]));
                if width == DisplayCol::ZERO {
                    assert!(shown.is_empty());
                    continue;
                }
                assert!(caret < width, "{line:?} {cursor}: {caret:?} in {width:?}");
                // Scrolled no further than needed: one more char would not fit.
                if let Some(c) = line[..shown.start].chars().next_back() {
                    let wider = &line[shown.start - c.len_utf8()..cursor];
                    assert!(DisplayCol::of(wider) >= width, "{line:?} {cursor}");
                }
            }
        }
    }
}

#[test]
fn truncation_fits_and_keeps_what_fits() {
    for line in lines(300) {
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
    assert_eq!(truncate("abc", DisplayCol::ZERO), "");
}
