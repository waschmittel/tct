use super::*;
use ratatui::style::{Modifier, Style};

use crate::alert::Alert;
use crate::syntax::line::{citation_marker_len, hanging_indent};

fn render(text: &str, accent: Color, width: usize) -> Rendered {
    MarkdownRenderer::new(text, DisplayCol::new(width), accent).render()
}

/// The read view's spans for a single plain line.
fn highlight_line(line: &str, accent: Color) -> Vec<Span<'static>> {
    spans(line, &classify(&[line], accent)[0].runs, 0..line.len())
}

fn line_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn tables_are_aligned_and_drawn_with_box_pipes_without_extra_rows() {
    let r = render("| a | bb |\n|:-|-:|\n| ccc | d |", Color::Cyan, 10);
    let rows: Vec<String> = r.lines().iter().map(line_text).collect();
    assert_eq!(rows, ["│  a  │ bb  │", "├─────┼─────┤", "│ ccc │   d │"]);
}

fn colored(r: &Rendered, color: Color) -> Vec<String> {
    r.lines()
        .iter()
        .flat_map(|l| l.spans.iter())
        .filter(|s| s.style.fg == Some(color))
        .map(|s| s.content.to_string())
        .collect()
}

#[test]
fn footnotes_are_colored_but_the_text_is_unchanged() {
    let src = "A[^1] b `c[^2]` d[^my-note].\n\n[^1]: Note *text*[^2]\n  [^my-note]:x";
    let r = render(src, Color::Cyan, WRAP_WIDTH.get());
    let text: Vec<String> = r.lines().iter().map(line_text).collect();
    assert_eq!(text.join("\n"), src);
    assert_eq!(
        colored(&r, Color::Magenta),
        ["[^1]", "[^my-note]", "[^1]:", "[^2]", "  [^my-note]:"]
    );
}

#[test]
fn footnotes_in_code_blocks_and_malformed_ones_stay_plain() {
    let r = render(
        "```\n[^1]: x\n```\n[^] [^a b]",
        Color::Cyan,
        WRAP_WIDTH.get(),
    );
    assert!(colored(&r, Color::Magenta).is_empty());
}

#[test]
fn matrix_has_no_outer_borders_and_first_column_bold() {
    let r = render("|  | x |\n|---|---|\n| row | 1 |", Color::Cyan, 10);
    let rows: Vec<String> = r.lines().iter().map(line_text).collect();
    assert!(
        rows.iter()
            .all(|r| r.starts_with(' ') || r.starts_with('─')),
        "no left border: {rows:?}"
    );
    assert!(
        rows.iter().all(|r| r.ends_with(' ') || r.ends_with('─')),
        "no right border: {rows:?}"
    );
    assert!(
        rows[1].starts_with('─') && rows[1].ends_with('─'),
        "{rows:?}"
    );
    assert!(rows[2].contains('│'), "inner border stays: {rows:?}");
    let bold = |l: &Line, t: &str| {
        l.spans
            .iter()
            .any(|s| s.content.contains(t) && s.style.add_modifier.contains(Modifier::BOLD))
    };
    assert!(bold(&r.lines()[2], "row") && !bold(&r.lines()[2], "1"));
    // A normal table keeps its left border and plain first column.
    let n = render("| h | x |\n|---|---|\n| row | 1 |", Color::Cyan, 10);
    assert!(line_text(&n.lines()[0]).starts_with('│') && line_text(&n.lines()[1]).starts_with('├'));
    assert!(!bold(&n.lines()[2], "row"));
}

#[test]
fn table_rows_are_never_wrapped() {
    let r = render(
        "| aaaaaaaaaa | bbbbbbbbbb |\n| - | - |\n| c | d |",
        Color::Cyan,
        8,
    );
    assert_eq!(r.lines().len(), 3);
    assert_eq!(line_text(&r.lines()[0]), "│ aaaaaaaaaa │ bbbbbbbbbb │");
}

#[test]
fn pipes_without_a_delimiter_row_stay_plain_text() {
    let r = render("| a | b |\n| c | d |", Color::Cyan, 40);
    assert_eq!(line_text(&r.lines()[0]), "| a | b |");
}

#[test]
fn pipes_in_code_blocks_are_left_alone() {
    let r = render("```\n| a |\n| - |\n```", Color::Cyan, 40);
    assert_eq!(line_text(&r.lines()[1]), "  | a |");
}

#[test]
fn widest_table_line_measures_display_width() {
    assert_eq!(
        widest_table_line("text\n| 日本 | b |\n|-|-|\n| a |").get(),
        12
    );
    assert_eq!(widest_table_line("no table").get(), 0);
    // Only tables count: not pipe lines in code or without a delimiter row.
    assert_eq!(
        widest_table_line("```\n| a wide line in code |\n|-|\n```").get(),
        0
    );
    assert_eq!(widest_table_line("| no | delimiter row |\n| x |").get(), 0);
    // Measured as drawn: tabs expanded (`crate::tabs`).
    assert_eq!(widest_table_line("| a\t| b |\n|-|-|").get(), 9); // not 8: the tab takes a column
}

#[test]
fn test_highlight_lines_code_block() {
    let r = render("```\nfn main() {}\n```", Color::Cyan, WRAP_WIDTH.get());
    assert_eq!(r.lines().len(), 3);
}

#[test]
fn test_highlight_lines_heading() {
    let r = render("# Hello", Color::Cyan, WRAP_WIDTH.get());
    assert!(!r.lines().is_empty());
}

#[test]
fn highlight_line_bold_italic() {
    let spans = highlight_line("a ***both*** b", Color::Cyan);
    let m = spans.iter().find(|s| s.content == "both").expect("span");
    assert!(
        m.style
            .add_modifier
            .contains(Modifier::BOLD | Modifier::ITALIC)
    );
}

#[test]
fn test_highlight_line_bold() {
    let spans = highlight_line("this is **bold** text", Color::Cyan);
    assert!(!spans.is_empty());
}

#[test]
fn test_wrap_spans_no_wrap_needed() {
    let spans = vec![Span::raw("short text")];
    let lines = wrap_spans(spans, 80);
    assert_eq!(lines.len(), 1);
}

#[test]
fn test_wrap_spans_wraps_at_boundary() {
    let text = "word ".repeat(20); // 100 chars
    let spans = vec![Span::raw(text)];
    let lines = wrap_spans(spans, 80);
    assert!(lines.len() >= 2);
    for line in &lines {
        let len: usize = line.spans.iter().map(|s| s.content.len()).sum();
        assert!(len <= 80, "line length {len} exceeds 80");
    }
}

#[test]
fn test_wrap_spans_preserves_style() {
    let text = "word ".repeat(20);
    let style = Style::default().fg(Color::Red);
    let spans = vec![Span::styled(text, style)];
    let lines = wrap_spans(spans, 80);
    assert!(lines.len() >= 2);
    for line in &lines {
        for span in &line.spans {
            assert_eq!(span.style.fg, Some(Color::Red));
        }
    }
}

#[test]
fn test_wrap_spans_zero_width() {
    let spans = vec![Span::raw("hello")];
    let lines = wrap_spans(spans, 0);
    assert_eq!(lines.len(), 1);
}

#[test]
fn test_highlight_lines_wraps_long_paragraph() {
    let text = "word ".repeat(30); // 150 chars paragraph
    let r = render(&text, Color::Cyan, WRAP_WIDTH.get());
    assert!(r.lines().len() >= 2);
}

#[test]
fn test_wrap_spans_content_matches_source() {
    let source = "hello world foo bar baz qux quux corge grault";
    let spans = vec![Span::raw(source.to_string())];
    let lines = wrap_spans(spans, 20);
    // Concatenating all visual line content + one space per break should reconstruct source
    let mut reconstructed = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            reconstructed.push(' ');
        }
        for span in &line.spans {
            reconstructed.push_str(&span.content);
        }
    }
    assert_eq!(reconstructed, source);
}

#[test]
fn test_wrap_spans_umlaut_panic() {
    let span = Span::raw("äöü"); // 6 bytes
    let spans = vec![span];
    // If we wrap at 1, it might try to slice at byte 1, which is middle of 'ä'.
    wrap_spans(spans, 1);
}

#[test]
fn test_highlight_lines_empty_input() {
    let r = render("", Color::Cyan, WRAP_WIDTH.get());
    assert!(r.lines().is_empty());
}

#[test]
fn test_highlight_line_empty_string() {
    let spans = highlight_line("", Color::Cyan);
    assert!(spans.is_empty());
}

#[test]
fn test_wrap_spans_empty() {
    let lines = wrap_spans(vec![], 80);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].spans.is_empty());
}

#[test]
fn test_wrap_long_no_space_word() {
    // 200-char word, no spaces — must hard-wrap
    let text: String = std::iter::repeat_n('x', 200).collect();
    let lines = wrap_spans(vec![Span::raw(text)], 80);
    assert!(lines.len() >= 3);
    for line in &lines {
        let len: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
        assert!(len <= 80, "line length {len} exceeds 80");
    }
}

#[test]
fn test_wrap_spans_emoji_no_panic() {
    // Multi-byte emoji at wrap boundary
    let text = "😀 ".repeat(40);
    wrap_spans(vec![Span::raw(text)], 10);
}

#[test]
fn test_wrap_spans_combining_chars_no_panic() {
    // Combining diacritic
    let text = "é\u{0301}".repeat(20); // many combining marks
    wrap_spans(vec![Span::raw(text)], 5);
}

#[test]
fn test_highlight_lines_nested_backtick_in_text() {
    // ` inside text, not a fence — should not crash
    let r = render("inline `code` and **bold**", Color::Cyan, WRAP_WIDTH.get());
    assert!(!r.lines().is_empty());
}

#[test]
fn test_highlight_lines_code_block_with_inline_markers() {
    // Inside a code block, ** should not be interpreted as bold
    let r = render("```\n**not bold**\n```", Color::Cyan, WRAP_WIDTH.get());
    let lines = r.lines();
    assert_eq!(lines.len(), 3);
    // Middle line should be styled as code (green)
    let middle_style = lines[1].spans[0].style;
    assert_eq!(middle_style.fg, Some(Color::Green));
}

#[test]
fn test_highlight_lines_unterminated_code_block() {
    // Opening ``` with no close — all subsequent lines styled as code
    let r = render("```\ncode line\nstill code", Color::Cyan, WRAP_WIDTH.get());
    assert_eq!(r.lines().len(), 3);
}

#[test]
fn code_spans_win_and_closers_must_touch_text() {
    // Shared rules (`crate::inline_markup`); the PDF reads the same spans.
    let styled = |text: &str| -> Vec<(String, Style)> {
        highlight_line(text, Color::Cyan)
            .into_iter()
            .filter(|s| s.style != Style::default())
            .map(|s| (s.content.to_string(), s.style))
            .collect()
    };
    let bold = Style::default().add_modifier(Modifier::BOLD);
    assert!(styled("**a `b**` c**").contains(&("a `b**` c".into(), bold)));
    let code = styled("**bold `code **x**` y");
    assert!(code.iter().all(|(_, s)| *s != bold), "{code:?}");
    assert!(
        code.iter()
            .any(|(t, s)| t == "code **x**" && s.fg == Some(Color::Green))
    );
    for text in ["**bold and *italic", "2 * 3 * 4", "******"] {
        assert!(styled(text).is_empty(), "{text:?}: {:?}", styled(text));
    }
}

#[test]
fn test_highlight_line_unclosed_bold() {
    // ** with no closing — should not crash, render as literal
    let spans = highlight_line("this is **unclosed", Color::Cyan);
    assert!(!spans.is_empty());
}

#[test]
fn test_wrap_spans_unicode_text_within_budget() {
    // CJK chars count as 1 char each; should not overflow
    let text = "你好世界".repeat(5); // 20 chars
    let lines = wrap_spans(vec![Span::raw(text)], 10);
    for line in &lines {
        let len: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
        assert!(len <= 10);
    }
}

#[test]
fn test_list_indentation_wrapping() {
    let text = "- This is a very long list item that should be wrapped and indented correctly.";
    let accent = Color::Cyan;

    // Test unsorted list
    let highlighted = highlight_line(text, accent);
    let wrapped = wrap_spans_with_indent(highlighted, DisplayCol::new(20), DisplayCol::new(2));

    assert!(wrapped.len() > 1);
    // Second line should start with 2 spaces
    assert!(wrapped[1].spans[0].content.starts_with("  "));

    // Test numbered list
    let text2 = "123. This is another long list item.";
    let highlighted2 = highlight_line(text2, accent);
    let wrapped2 = wrap_spans_with_indent(highlighted2, DisplayCol::new(10), DisplayCol::new(5));
    assert!(wrapped2.len() > 1);
    assert!(wrapped2[1].spans[0].content.starts_with("     "));
}

#[test]
fn test_detect_list_indent_citations() {
    assert_eq!(hanging_indent("> a citation").get(), 2);
    assert_eq!(hanging_indent("  > an indented citation").get(), 4);
    assert_eq!(hanging_indent(">> a nested citation").get(), 3);
    assert_eq!(hanging_indent("> > spaced nested citation").get(), 4);
    assert_eq!(hanging_indent("> ").get(), 2);
    assert_eq!(hanging_indent(">").get(), 1);
    assert_eq!(hanging_indent(">= 5").get(), 0);
    assert_eq!(hanging_indent("plain text").get(), 0);
}

#[test]
fn quote_fence_is_not_a_citation_marker() {
    assert_eq!(citation_marker_len(">>>"), None);
    assert_eq!(citation_marker_len(">>> x"), Some(4));
    let text = ">>>\nquoted line\n>>>\nplain";
    let r = render(text, Color::Cyan, 80);
    let l: Vec<String> = r.lines().iter().map(|l| l.to_string()).collect();
    assert_eq!(l, vec![">>>", "quoted line", ">>>", "plain"]);
}

#[test]
fn alerts_keep_their_width_and_show_the_kind_in_capitals_and_color() {
    let text = "> [!note]\n> body\n> more\nplain\n>>> [!WARNING]\nx\n\ny\n>>>\n>>> [!tip]\nz\n>>>";
    let r = render(text, Color::Cyan, WRAP_WIDTH.get());
    let rows: Vec<String> = r.lines().iter().map(line_text).collect();
    assert_eq!(rows[0], "> NOTE   ");
    assert_eq!(rows[1], "> body");
    assert_eq!(rows[3], "plain");
    assert_eq!(rows[4], ">>> WARNING   ");
    assert_eq!(rows[9], ">>> TIP   ");
    let fg = |i: usize| r.lines()[i].spans.last().unwrap().style.fg;
    assert_eq!(fg(0), Some(Alert::Note.tui_color()));
    assert_eq!(fg(1), Some(Alert::Note.tui_color()));
    assert_eq!(fg(3), None, "ends with the quote");
    assert_eq!(fg(5), Some(Alert::Warning.tui_color()));
    assert_eq!(fg(8), Some(Alert::Warning.tui_color()), "closing fence");
    assert_eq!(DisplayCol::of(&rows[0]), DisplayCol::of("> [!note]"));
}

#[test]
fn code_between_quotes_ends_the_first_so_the_second_can_be_an_alert() {
    // As in the PDF (`export::blocks`): the code block ends `> a`.
    let rows = render_texts("> a\n```\ncode\n```\n> [!note]\n> body", WRAP_WIDTH.get());
    assert_eq!(rows[4], "> NOTE   ");
}

#[test]
fn tag_not_at_the_start_of_a_quote_or_unknown_stays_literal() {
    let rows = render_texts(
        "> a\n> [!note]\n> [!bogus]\n>>> [!bogus]\nq\n>>>",
        WRAP_WIDTH.get(),
    );
    assert_eq!(rows[1], "> [!note]");
    assert_eq!(rows[2], "> [!bogus]");
    assert_eq!(rows[3], ">>> [!bogus]");
}

#[test]
fn test_citation_indentation_wrapping() {
    let text = "> This is a very long citation that should be wrapped and indented correctly.";
    let lines = render_texts(text, 25);
    assert!(lines.len() > 1);
    assert!(lines[0].starts_with("> "));
    for l in &lines[1..] {
        assert!(
            l.starts_with("  "),
            "citation continuation not indented: {l:?}"
        );
    }
    assert_fits(&lines, 25);
}

// The editor's rows (ADR-0015); `snapshot_tests::line_breaks` compares both
// views over a corpus, these pin the cases the read view used to break apart.

#[test]
fn a_word_ending_at_the_edge_stays_on_its_row() {
    // The space after it goes into the editor's caret column.
    assert_eq!(render_texts("aa bbbb cc", 7), ["aa bbbb ", "cc"]);
}

#[test]
fn spaces_at_a_break_are_kept() {
    assert_eq!(render_texts("aaaa  bbbb", 4), ["aaaa", "  ", "bbbb"]);
}

#[test]
fn a_long_word_after_text_starts_a_fresh_row() {
    assert_eq!(render_texts("ab abcdefghij", 5), ["ab ", "abcde", "fghij"]);
}

#[test]
fn breaks_follow_hyphens_and_ideographic_spaces_but_not_no_break_spaces() {
    assert_eq!(render_texts("aaa foo-bar", 8), ["aaa foo-", "bar"]);
    assert_eq!(render_texts("aa bb\u{3000}cc", 6), ["aa bb\u{3000}", "cc"]);
    assert_eq!(render_texts("aaa bb\u{a0}cc", 6), ["aaa ", "bb\u{a0}cc"]);
}

#[test]
fn lines_in_a_multiline_quote_and_fences_wrap_like_the_editor() {
    let rows = render_texts(">>>\n- aaa bbb ccc\n>>>\n```lang aaa bbb", 8);
    assert_eq!(
        rows,
        [
            ">>>", "- aaa ", "  bbb ", "  ccc", ">>>", "```lang ", "aaa bbb"
        ]
    );
}

#[test]
fn a_deep_hanging_indent_is_not_capped() {
    // As long as two columns remain for text, as in the editor (the old view
    // capped it at half the width).
    let rows = render_texts("      - aaaa bbbb cccc", 12);
    assert_eq!(rows, ["      - aaaa ", "        bbbb ", "        cccc"]);
}

fn render_texts(text: &str, width: usize) -> Vec<String> {
    render(text, Color::Cyan, width)
        .lines()
        .iter()
        .map(line_text)
        .collect()
}

/// No rendered line may be wider than the wrap width, or the view clips it —
/// but for the space ending a row, which the editor puts into its caret column.
fn assert_fits(lines: &[String], width: usize) {
    for l in lines {
        assert!(
            DisplayCol::of(l.trim_end()).get() <= width && DisplayCol::of(l).get() <= width + 1,
            "line wider than {width}: {l:?}"
        );
    }
}

#[test]
fn wide_chars_wrap_by_display_width_and_keep_all_text() {
    // CJK takes two columns: counting chars overflowed the view and the row's
    // end was cut off at the popup border.
    let src = "Wide: 日本語のテキスト **太字のテキストが折り返す** and `code` end.";
    let squeeze = |s: &str| s.split_whitespace().collect::<String>();
    for width in 4..=60 {
        let lines = render_texts(src, width);
        assert_fits(&lines, width);
        assert_eq!(squeeze(&lines.join(" ")), squeeze(src), "width {width}");
    }
    let lines = render_texts("- 日本語のテキストが折り返す", 10);
    assert_fits(&lines, 10);
    assert!(lines[1..].iter().all(|l| l.starts_with("  ")), "{lines:?}");
}

#[test]
fn a_char_wider_than_the_row_still_ends_wrapping() {
    let lines = render_texts("日本 語", 1);
    assert_eq!(lines.concat().replace(' ', ""), "日本語");
}

#[test]
fn deeply_indented_list_item_never_overflows_and_keeps_all_text() {
    let words = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima";
    for indent in [0usize, 2, 8, 20, 30, 38, 39, 40, 41, 60] {
        for width in [20usize, 30, 40, 80] {
            let src = format!("{}- {words}", " ".repeat(indent));
            let lines = render_texts(&src, width);
            assert_fits(&lines, width);
            let joined: String = lines.join(" ");
            let got: Vec<&str> = joined.split_whitespace().collect();
            let want: Vec<&str> = src.split_whitespace().collect();
            assert_eq!(
                got, want,
                "text lost/changed (indent {indent}, width {width})"
            );
        }
    }
}

#[test]
fn continuation_lines_after_first_break_in_a_span_are_indented_within_width() {
    // A single long span breaks several times; every continuation line
    // must use the reduced (width - indent) budget, not the full width.
    let lines = render_texts("    - aaaa bbbb cccc dddd eeee ffff gggg hhhh", 20);
    assert!(lines.len() > 2);
    assert_fits(&lines, 20);
    for l in &lines[1..] {
        assert!(l.starts_with("      "), "continuation not indented: {l:?}");
    }
}

#[test]
fn indent_wider_than_width_still_shows_the_last_words() {
    let lines = render_texts("          - one two three four five six", 12);
    assert_fits(&lines, 12);
    assert!(lines.last().unwrap().contains("six"));
}

// --- Classification (shared by the read view and the editor) ---

/// Documents that exercise every block kind, plus pseudo-random markup soup.
#[test]
fn classify_covers_every_line_gaplessly_on_char_boundaries() {
    for doc in crate::test_support::markdown_corpus() {
        let lines: Vec<&str> = doc.lines().collect();
        let styled = classify(&lines, Color::Cyan);
        assert_eq!(styled.len(), lines.len(), "one entry per line: {doc:?}");
        for (line, styled) in lines.iter().zip(&styled) {
            let mut at = 0;
            for run in &styled.runs {
                assert_eq!(
                    run.range.start, at,
                    "gap or overlap in {line:?}: {styled:?}"
                );
                assert!(run.range.start <= run.range.end, "{line:?}: {styled:?}");
                assert!(line.is_char_boundary(run.range.end), "{line:?}: {styled:?}");
                at = run.range.end;
            }
            assert_eq!(
                at,
                line.len(),
                "runs end before the line: {line:?}: {styled:?}"
            );
        }
    }
}

/// The style of every char of a classified source line.
fn source_styles(line: &str, styled: &StyledLine) -> Vec<Style> {
    styled
        .runs
        .iter()
        .flat_map(|r| std::iter::repeat_n(r.style, line[r.range.clone()].chars().count()))
        .collect()
}

fn visual_styles(line: &Line) -> Vec<Style> {
    line.spans
        .iter()
        .flat_map(|s| std::iter::repeat_n(s.style, s.content.chars().count()))
        .collect()
}

#[test]
fn classify_styles_match_the_read_view_char_for_char() {
    // A table in its canonical (already aligned) form renders unchanged.
    let table: Vec<String> = ["| a | **bb** |", "|:-|-:|", "| `ccc` | d[^1] |"]
        .map(String::from)
        .to_vec();
    let table = crate::insert::table::Table::parse(&table)
        .unwrap()
        .render()
        .lines;
    let matrix: Vec<String> = ["|  | x |", "|---|---|", "| row | 1 |"]
        .map(String::from)
        .to_vec();
    let matrix = crate::insert::table::Table::parse(&matrix)
        .unwrap()
        .render()
        .lines;
    let doc = [
        "# Title",
        "Some **bold**, *italic*, ***both***, ~~gone~~, `code` and a ref[^1].",
        "  - nested *item*",
        "12. numbered",
        "> quoted *text*",
        "> [!warning]",
        "> careful",
        "",
        ">>> [!tip]",
        "inside the alert",
        ">>>",
        ">>>",
        "plain quote",
        ">>>",
        "```rust",
        "let x = **not bold**;",
        "",
        "```",
        &table.join("\n"),
        "",
        &matrix.join("\n"),
        "[^1]: The *note*.",
    ]
    .join("\n");
    let lines: Vec<&str> = doc.lines().collect();
    let styled = classify(&lines, Color::Cyan);
    let rendered = render(&doc, Color::Cyan, 200);
    assert_eq!(
        rendered.lines().len(),
        lines.len(),
        "nothing wraps at width 200"
    );
    let mut in_code = false;
    for ((line, styled), visual) in lines.iter().zip(&styled).zip(rendered.lines()) {
        let mut want = source_styles(line, styled);
        if in_code && !line.starts_with("```") {
            // The read view indents code-block lines by two.
            want.splice(0..0, [styled.runs[0].style; 2]);
        }
        in_code ^= line.starts_with("```");
        assert_eq!(visual_styles(visual), want, "styles differ on {line:?}");
    }
}

#[test]
fn classify_styles_table_source_lines_in_place() {
    let lines = ["| a | b |", "|---|---|", "| c | d |"];
    let styled = classify(&lines, Color::Cyan);
    let pipes = |i: usize| -> Vec<usize> {
        styled[i]
            .runs
            .iter()
            .filter(|r| r.glyph == Glyph::Pipe)
            .map(|r| r.range.start)
            .collect()
    };
    assert_eq!(pipes(0), [0, 4, 8]);
    assert_eq!(pipes(2), [0, 4, 8]);
    assert_eq!(styled[1].runs.len(), 1);
    assert_eq!(styled[1].runs[0].glyph, Glyph::Rule { matrix: false });
    let header_bold = styled[0]
        .runs
        .iter()
        .filter(|r| r.glyph == Glyph::Text && !lines[0][r.range.clone()].trim().is_empty())
        .all(|r| r.style.add_modifier.contains(Modifier::BOLD));
    assert!(header_bold, "{:?}", styled[0]);
    assert!(styled.iter().all(|s| s.layout == Layout::Verbatim));

    // A matrix's outer pipes are blanked; an unparsable block stays plain text.
    let styled = classify(&["|  | x |", "|---|---|", "| r | 1 |"], Color::Cyan);
    let glyphs: Vec<Glyph> = styled[2].runs.iter().map(|r| r.glyph).collect();
    assert_eq!(glyphs.first(), Some(&Glyph::Blank));
    assert_eq!(glyphs.last(), Some(&Glyph::Blank));
}

#[test]
fn inline_markup_stays_inside_its_table_cell() {
    // Cells are parsed on their own, as the PDF reads them.
    let lines = ["| h | i | j |", "|---|---|---|", "| **a | b** | `c | d` |"];
    let styled = classify(&lines, Color::Cyan);
    let row = &styled[2].runs;
    assert!(
        row.iter()
            .all(|r| r.style.add_modifier.is_empty() && r.style.bg.is_none()),
        "no bold, no code span: {row:?}"
    );
}

#[test]
fn every_table_pipe_is_gray_in_the_source() {
    // The editor shows the source, so a pipe the read view blanks (a matrix's
    // outer borders) still needs the border color there.
    for table in [
        ["| a | b |", "|---|---|", "| c | d |"],
        ["|  | x |", "|---|---|", "| row | 1 |"],
        ["|  | x | y |", "|:-|:-:|-:|", "| r | a \\| b | 1 |"],
    ] {
        for (line, styled) in table.iter().zip(classify(&table, Color::Cyan)) {
            for (i, c) in line.char_indices() {
                if c != '|' || line[..i].ends_with('\\') {
                    continue;
                }
                let run = styled.runs.iter().find(|r| r.range.contains(&i)).unwrap();
                assert_eq!(run.style.fg, Some(Color::DarkGray), "{line:?} col {i}");
            }
        }
    }
}

#[test]
fn classify_marks_substituted_glyphs_but_keeps_source_ranges() {
    let lines = ["> [!note] ", "\t- item", ">>> [!caution]", "x", ">>>"];
    let styled = classify(&lines, Color::Cyan);
    let tag = &styled[0].runs.last().unwrap();
    assert_eq!(tag.glyph, Glyph::AlertTag(Alert::Note));
    assert_eq!(&lines[0][tag.range.clone()], "[!note] ");
    assert_eq!(styled[1].runs[0].glyph, Glyph::Blank);
    assert_eq!(&lines[1][styled[1].runs[0].range.clone()], "\t");
    // A raw tab is a control char, which ratatui does not draw (callers
    // expand tabs first, ADR-0030): the indent is the `- ` alone.
    assert_eq!(hanging_indent(lines[1]), DisplayCol::new(2));
    let fence = &styled[2].runs[1];
    assert_eq!(fence.glyph, Glyph::AlertTag(Alert::Caution));
    assert_eq!(&lines[2][fence.range.clone()], "[!caution]");
    assert_eq!(styled[3].runs[0].style.fg, Some(Alert::Caution.tui_color()));
}

#[test]
fn hanging_indents_are_display_columns_not_bytes() {
    // U+3000: three bytes, two columns; U+00A0: two bytes, one column.
    let lines = ["\u{3000}- item", "\u{a0}> [!note]", "\u{a0}> body"];
    let indents: Vec<DisplayCol> = lines.iter().map(|l| hanging_indent(l)).collect();
    assert_eq!(indents, [4, 3, 3].map(DisplayCol::new));

    let text = format!("\u{3000}- {}", "word ".repeat(30));
    let rows = render_texts(&text, 40);
    assert!(rows.len() > 1);
    for row in &rows[1..] {
        assert!(
            row.starts_with("    ") && !row.starts_with("     "),
            "{row:?}"
        );
    }
    // The first row's text starts where the continuations hang.
    assert_eq!(
        rows[0].find("word").map(|b| DisplayCol::of(&rows[0][..b])),
        Some(DisplayCol::new(4))
    );
}

#[test]
fn substituted_glyphs_keep_the_width_of_what_they_replace() {
    // U+3000: three bytes, two columns; U+00A0: two bytes, one column.
    for src in [
        "\u{3000}- item",
        "\u{a0}\u{a0}* item",
        "\u{3000}> quote",
        "\u{a0}1. one",
    ] {
        let rows = render_texts(src, WRAP_WIDTH.get());
        assert_eq!(
            DisplayCol::of(&rows[0]),
            DisplayCol::of(src),
            "{src:?} -> {:?}",
            rows[0]
        );
    }
    // A table's rows, its rule included, line up behind a wide indent.
    let rows = render_texts(
        "\u{3000}| a | b |\n\u{3000}|---|---|\n\u{3000}| c | d |",
        40,
    );
    let widths: Vec<DisplayCol> = rows.iter().map(|r| DisplayCol::of(r)).collect();
    assert_eq!(widths, [widths[0]; 3], "{rows:?}");
}

/// The focus editor draws the rows outside the textarea's viewport itself
/// (ADR-0039): `EditorRows` must lay out and color the buffer exactly as the
/// textarea does, row for row, and place the cursor on the textarea's row.
#[test]
fn editor_rows_match_what_the_textarea_draws() {
    use crate::insert::text_area_input::{CARET_COLS, TEXT_STYLE, TextAreaInput};
    use crate::text_units::{CharCol, Cursor, Pos};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::widgets::{Paragraph, Widget};

    let mut texts = crate::test_support::markdown_corpus();
    texts.push(crate::test_support::MARKDOWN_VARIANTS.to_string());
    for text in &texts {
        for width in [12_u16, 37, 80] {
            let mut input = TextAreaInput::from_initial(text);
            // Park the cursor at the start, out of the way of the comparison.
            input.textarea.jump(Pos::new(0, CharCol::ZERO));
            let buffer = input.textarea.lines().to_vec();
            let rows = EditorRows::new(&buffer, DisplayCol::from(width), Color::Cyan);
            let lines: Vec<&str> = buffer.iter().map(String::as_str).collect();
            for (i, styled) in classify(&lines, Color::Cyan).iter().enumerate() {
                for run in &styled.runs {
                    if run.style != Style::default() && !run.range.is_empty() {
                        input.textarea.highlight(i, run.range.clone(), run.style, 5);
                    }
                }
            }
            let height = u16::try_from(rows.lines.len()).unwrap();
            let area = Rect::new(0, 0, width + CARET_COLS, height);
            let mut drawn = Buffer::empty(area);
            (&input.textarea).render(area, &mut drawn);
            // As the focus editor draws a fringe row.
            let mut expected = Buffer::empty(area);
            for (y, line) in rows.lines.iter().enumerate() {
                let row = Rect::new(0, y as u16, area.width, 1);
                Paragraph::new(line.clone())
                    .style(TEXT_STYLE)
                    .render(row, &mut expected);
            }
            for y in 0..height {
                for x in 0..area.width {
                    let (got, want) = (&drawn[(x, y)], &expected[(x, y)]);
                    if (x, y) == (0, 0) {
                        continue; // The cursor cell.
                    }
                    assert_eq!(
                        (got.symbol(), got.fg, got.modifier),
                        (want.symbol(), want.fg, want.modifier),
                        "width {width}, cell ({x},{y}) of:\n{text}"
                    );
                }
            }
            // The cursor's screen row: the start of every buffer line.
            for (row, &start) in rows.starts.iter().enumerate() {
                assert_eq!(rows.screen_row(row, 0), start);
            }
        }
    }
}

#[test]
fn row_starts_give_the_visual_line_of_every_source_line() {
    let r = render(
        "# a\nword word word\n| x |\n|---|\n| y |\nend",
        Color::Cyan,
        10,
    );
    assert_eq!(r.row_starts(), [0, 1, 3, 4, 5, 6]);
    assert_eq!(r.lines().len(), 7);
}

/// `cells` puts source bytes where the view draws them: across a wrapped
/// paragraph's rows (behind a list item's hanging indent), behind a code
/// line's indent, in a table's re-aligned text.
#[test]
fn cells_map_source_bytes_to_the_columns_they_are_drawn_at() {
    let text = "- one two three four\n```\ncode\n```\n|a|bb|\n|-|-|\n|ccc|d|";
    let r = render(text, Color::Cyan, 12);
    let rows: Vec<String> = r.lines().iter().map(line_text).collect();
    assert_eq!(rows[..3], ["- one two ", "  three four", "```"]);
    let c = |n| DisplayCol::new(n);
    // "two three" crosses the wrap: two pieces (the space ends the first
    // row), the second behind the hanging indent.
    let line = &r.texts()[0];
    let at = line.find("two").unwrap();
    assert_eq!(
        r.cells(0, at..at + "two three".len()),
        [(0, c(6)..c(10)), (1, c(2)..c(7))]
    );
    // Code: behind the view's two-column indent.
    assert_eq!(r.cells(2, 0..4), [(3, c(2)..c(6))]);
    // Tables: the re-aligned text is what is searched and mapped.
    assert_eq!(r.texts()[6], "| ccc | d   |");
    assert_eq!(r.cells(6, 2..5), [(7, c(2)..c(5))]);
    assert_eq!(rows[7], "│ ccc │ d   │");
    // An empty range: the place it sits at, also a line's end.
    assert_eq!(r.cells(0, at..at), [(0, c(6)..c(6))]);
    assert_eq!(r.cells(0, line.len()..line.len()), [(1, c(12)..c(12))]);
    // Out of range: clamped, or nothing.
    assert_eq!(r.cells(2, 2..99), [(3, c(4)..c(6))]);
    assert!(r.cells(99, 0..1).is_empty());
    assert_eq!(r.texts().len(), r.row_starts().len());
}
