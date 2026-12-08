//! Card-description markdown, parsed into the blocks the PDF layout draws.
//!
//! Mirrors the dialect the TUI preview understands (`ui/markdown/`): `#`
//! headings, `-`/`*`/`1.` list items, `>` citations and `>>>` multiline
//! quotes (both possibly alerts), fenced code, pipe tables, footnotes, and
//! `**bold**`, `*italic*`, `***both***`, `~~strike~~` and `` `code` `` inline.
//! Like the preview, every source line stays its own visual line.

use unicode_width::UnicodeWidthStr;

use super::lang::Lang;
use crate::alert::Alert;
use crate::code_fence;
use crate::footnote;
use crate::inline_markup::{Mark, span_at};
use crate::insert::table::{Table, is_table_line};
use crate::ui::markdown::{
    citation_marker_len, closes_quote, fence_alert, is_quote_fence, quote_alert, table_block_len,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Footnote reference: the run's text is the marker in brackets, set raised.
    pub sup: bool,
}

impl Style {
    pub const BOLD: Style = Style {
        bold: true,
        italic: false,
        strike: false,
        code: false,
        sup: false,
    };
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            style: Style::default(),
        }
    }

    /// The same text, in bold.
    pub fn bold(&self) -> Run {
        Run {
            text: self.text.clone(),
            style: Style {
                bold: true,
                ..self.style
            },
        }
    }
}

/// A line of an alert box: the title line (the kind in capitals) or a body line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InAlert {
    pub kind: Alert,
    pub title: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Block {
    Blank,
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    Text {
        /// Nesting depth of a list item (two source spaces per level).
        level: usize,
        marker: Option<String>,
        quote_depth: usize,
        alert: Option<InAlert>,
        runs: Vec<Run>,
    },
    Code(Vec<String>),
    Table(Table),
}

impl Block {
    /// A line that is neither a list item nor quoted.
    fn text(alert: Option<InAlert>, runs: Vec<Run>) -> Block {
        Block::Text {
            level: 0,
            marker: None,
            quote_depth: 0,
            alert,
            runs,
        }
    }
}

/// A footnote: the marker printed for it (its name, or a running number) and
/// one run list per source line.
pub struct Note {
    pub label: String,
    pub lines: Vec<Vec<Run>>,
}

/// A parsed description: its blocks and its footnotes in order of first
/// reference.
pub struct Doc {
    pub blocks: Vec<Block>,
    pub notes: Vec<Note>,
}

pub fn parse_doc(markdown: &str, lang: Lang) -> Doc {
    // Tabs as the editor and the read view show them.
    let markdown = crate::tabs::expand(markdown);
    let extracted = footnote::extract(&markdown);
    let lines: Vec<&str> = extracted.body.iter().map(String::as_str).collect();
    let mut blocks = parse_lines(&lines, lang);
    // Definitions usually close the text: the blank lines that set them
    // apart must not leave a gap at its end.
    if extracted.removed {
        while blocks.last() == Some(&Block::Blank) {
            blocks.pop();
        }
    }
    let notes = extracted
        .notes
        .iter()
        .map(|note| Note {
            label: note.label.clone(),
            lines: note
                .lines
                .iter()
                .map(|l| inline(l, Style::default(), lang))
                .collect(),
        })
        .collect();
    Doc { blocks, notes }
}

#[cfg(test)]
pub fn parse(markdown: &str) -> Vec<Block> {
    parse_doc(markdown, Lang::En).blocks
}

fn parse_lines(lines: &[&str], lang: Lang) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut idx = 0;
    // Between `>>>` fences.
    let mut in_fenced_quote = false;
    // The alert the current quote (fenced or of `>` lines) is.
    let mut alert: Option<Alert> = None;
    // The previous line was a `>` line, so this one continues its quote.
    let mut prev_cite = false;
    while idx < lines.len() {
        let line = lines[idx];
        if code_fence::is_fence(line) {
            let body: Vec<String> = lines[idx + 1..]
                .iter()
                .take_while(|l| !code_fence::is_fence(l))
                .map(|l| l.to_string())
                .collect();
            idx += body.len() + 2;
            blocks.push(Block::Code(body));
            prev_cite = false;
            continue;
        }
        if is_quote_fence(line) && (!in_fenced_quote || closes_quote(line)) {
            in_fenced_quote = !in_fenced_quote;
            alert = if in_fenced_quote {
                fence_alert(line)
            } else {
                None
            };
            blocks.extend(alert.map(|kind| title(kind, lang)));
            prev_cite = false;
            idx += 1;
            continue;
        }
        if in_fenced_quote {
            let block = parse_line(line, lang);
            blocks.push(match alert {
                Some(kind) => in_alert(block, kind),
                None => quoted_once_more(block),
            });
            idx += 1;
            continue;
        }
        if let Some((table, len)) = table_at(&lines[idx..]) {
            blocks.push(Block::Table(table));
            prev_cite = false;
            idx += len;
            continue;
        }
        let trimmed = line.trim_start();
        let block = if let Some(marker) = citation_marker_len(trimmed) {
            // An alert tag only counts on the first line of a quote.
            let first = !prev_cite;
            if first {
                alert = quote_alert(line);
            }
            prev_cite = true;
            match alert {
                Some(kind) if first => title(kind, lang),
                Some(kind) => in_alert(parse_line(&trimmed[marker..], lang), kind),
                None => parse_line(line, lang),
            }
        } else {
            prev_cite = false;
            alert = None;
            parse_line(line, lang)
        };
        blocks.push(block);
        idx += 1;
    }
    blocks
}

/// The pipe table starting at `lines[0]` and how many lines it takes.
fn table_at(lines: &[&str]) -> Option<(Table, usize)> {
    if !is_table_line(lines[0]) {
        return None;
    }
    let len = table_block_len(lines)?;
    let rows: Vec<String> = lines[..len].iter().map(|l| l.to_string()).collect();
    Table::parse(&rows).map(|table| (table, len))
}

/// A line inside a plain `>>>` quote: one level deeper than it reads alone.
fn quoted_once_more(mut block: Block) -> Block {
    if let Block::Text { quote_depth, .. } = &mut block {
        *quote_depth += 1;
    }
    block
}

/// The title line of an alert box.
fn title(kind: Alert, lang: Lang) -> Block {
    let runs = vec![Run {
        text: lang.alert_title_upper(kind),
        style: Style::BOLD,
    }];
    Block::text(Some(InAlert { kind, title: true }), runs)
}

/// A body line of an alert box; blank and heading lines stay inside the box.
fn in_alert(block: Block, kind: Alert) -> Block {
    let alert = Some(InAlert { kind, title: false });
    match block {
        Block::Text {
            level,
            marker,
            quote_depth,
            runs,
            ..
        } => Block::Text {
            level,
            marker,
            quote_depth,
            alert,
            runs,
        },
        Block::Heading { runs, .. } => Block::text(alert, runs.iter().map(Run::bold).collect()),
        _ => Block::text(alert, Vec::new()),
    }
}

fn parse_line(line: &str, lang: Lang) -> Block {
    if line.trim().is_empty() {
        return Block::Blank;
    }
    if let Some((level, rest)) = heading(line) {
        return Block::Heading {
            level,
            runs: inline(rest, Style::default(), lang),
        };
    }

    let trimmed = line.trim_start();
    // In columns, as the editor and the read view show it (U+00A0 is two
    // bytes but one column).
    let indent = line[..line.len() - trimmed.len()].width();

    if let Some(marker_len) = citation_marker_len(trimmed) {
        let quote_depth = trimmed[..marker_len].matches('>').count();
        return Block::Text {
            level: 0,
            marker: None,
            quote_depth,
            alert: None,
            runs: inline(&trimmed[marker_len..], Style::default(), lang),
        };
    }
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
    {
        let marker = if indent >= 2 { "◦" } else { "•" };
        return list_item(indent, marker.to_string(), rest, lang);
    }
    if let Some(dot) = trimmed.find(". ")
        && trimmed[..dot].parse::<u64>().is_ok()
    {
        return list_item(
            indent,
            format!("{}.", &trimmed[..dot]),
            &trimmed[dot + 2..],
            lang,
        );
    }
    Block::text(None, inline(line, Style::default(), lang))
}

fn list_item(indent: usize, marker: String, text: &str, lang: Lang) -> Block {
    Block::Text {
        level: indent / 2,
        marker: Some(marker),
        quote_depth: 0,
        alert: None,
        runs: inline(text, Style::default(), lang),
    }
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    line[hashes..]
        .strip_prefix(' ')
        .map(|rest| (hashes as u8, rest))
}

/// How a footnote reference is printed, in the text and in front of its note.
pub fn note_marker(label: &str) -> String {
    format!("[{label}]")
}

/// Split `text` into styled runs; `base` is the style of unmarked text.
pub fn inline(text: &str, base: Style, lang: Lang) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut runs = Vec::new();
    // Unmarked text is the stretch `start..i`.
    let mut start = 0;
    let mut i = 0;

    let flush = |from: usize, to: usize, runs: &mut Vec<Run>| {
        if from < to {
            runs.push(Run {
                text: typeset(&chars, from, to, lang),
                style: base,
            });
        }
    };

    while i < chars.len() {
        // `footnote::extract` wrapped the marker of each resolved reference.
        if chars[i] == footnote::OPEN
            && let Some(len) = chars[i + 1..].iter().position(|&c| c == footnote::CLOSE)
        {
            flush(start, i, &mut runs);
            let label: String = chars[i + 1..i + 1 + len].iter().collect();
            runs.push(Run {
                text: note_marker(&label),
                style: Style { sup: true, ..base },
            });
            i += len + 2;
            start = i;
            continue;
        }
        // Same spans as the terminal read view (ADR-0029).
        if let Some(span) = span_at(&chars, i) {
            flush(start, i, &mut runs);
            let content = span.content();
            let style = mark_style(span.mark, base);
            runs.push(Run {
                text: if style.code {
                    chars[content].iter().collect()
                } else {
                    typeset(&chars, content.start, content.end, lang)
                },
                style,
            });
            i = span.end();
            start = i;
            continue;
        }
        i += 1;
    }
    flush(start, chars.len(), &mut runs);
    runs
}

/// `base` with the emphasis of `mark` added.
fn mark_style(mark: Mark, base: Style) -> Style {
    match mark {
        Mark::BoldItalic => Style {
            bold: true,
            italic: true,
            ..base
        },
        Mark::Bold => Style { bold: true, ..base },
        Mark::Strike => Style {
            strike: true,
            ..base
        },
        Mark::Italic => Style {
            italic: true,
            ..base
        },
        Mark::Code => Style { code: true, ..base },
    }
}

/// `chars[from..to]` with `...` as an ellipsis, straight quotes as the
/// language's typographic ones, `--`/`---` as en/em dash and a spaced ` - `
/// as a spaced en dash (never applied to code).
fn typeset(chars: &[char], from: usize, to: usize, lang: Lang) -> String {
    let mut out = String::new();
    let mut i = from;
    while i < to {
        match chars[i] {
            '.' if i + 3 <= to && chars[i + 1] == '.' && chars[i + 2] == '.' => {
                out.push('\u{2026}');
                i += 3;
                continue;
            }
            '"' | '\'' => out.push_str(&quote(chars, i, lang)),
            ' ' if spaced_hyphen(chars, i, to) => {
                out.push_str(" \u{2013} ");
                i += 3;
                continue;
            }
            '-' if let Some(len) = hyphen_run_dash(chars, i, to) => {
                out.push(if len == 2 { '\u{2013}' } else { '\u{2014}' });
                i += len;
                continue;
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// Is `chars[at..at + 3]` a ` - ` that is punctuation: words on both sides
/// (not two digits — `5 - 3` is arithmetic, a range or a score) and all three
/// characters inside the run (`to`)?
fn spaced_hyphen(chars: &[char], at: usize, to: usize) -> bool {
    if at + 3 > to || at == 0 || chars[at + 1] != '-' || chars[at + 2] != ' ' {
        return false;
    }
    let (Some(&before), Some(&after)) = (chars.get(at - 1), chars.get(at + 3)) else {
        return false;
    };
    let word = |c: char| !c.is_whitespace() && !matches!(c, '|' | '-');
    word(before)
        && word(after)
        && !(before.is_ascii_digit() && after.is_ascii_digit())
        && !literal_token(chars, at + 1)
}

/// A run of exactly two or three hyphens at `chars[at]` that is a dash and not
/// a flag (`--verbose`), an arrow (`-->`), part of a table rule (`|--:|`), a
/// URL, a path or an address; its length. Whole-line `---` never gets here.
fn hyphen_run_dash(chars: &[char], at: usize, to: usize) -> Option<usize> {
    let len = chars[at..to].iter().take_while(|&&c| c == '-').count();
    if !(2..=3).contains(&len) {
        return None;
    }
    let prev = at.checked_sub(1).map(|i| chars[i]);
    let next = chars.get(at + len).copied();
    if next == Some('-') || prev == Some('-') {
        return None;
    }
    let blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let glue = |c: Option<char>| c.is_some_and(|c| matches!(c, '|' | ':' | '<' | '>' | '='));
    if glue(prev) || glue(next) {
        return None;
    }
    // `--flag`: opens a word of its own.
    if blank(prev) && next.is_some_and(char::is_alphanumeric) {
        return None;
    }
    // Dashes sit between words, never at the very edge of the text.
    if prev.is_none() || next.is_none() || literal_token(chars, at) {
        return None;
    }
    Some(len)
}

/// Does the whitespace-delimited token around `chars[at]` look like a URL,
/// path or address (`://`, `@`, `/`) — text that must stay as typed?
fn literal_token(chars: &[char], at: usize) -> bool {
    let start = chars[..at]
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |i| i + 1);
    let end = chars[at..]
        .iter()
        .position(|c| c.is_whitespace())
        .map_or(chars.len(), |i| at + i);
    chars[start..end].iter().any(|&c| matches!(c, '/' | '@'))
}

/// The typographic form of the straight quote at `chars[at]`, judged by its
/// neighbors (emphasis markers are looked through).
fn quote(chars: &[char], at: usize, lang: Lang) -> String {
    let marker = |c: &char| matches!(c, '*' | '~' | '`');
    let prev = chars[..at].iter().rev().find(|c| !marker(c)).copied();
    let next = chars[at + 1..].iter().find(|c| !marker(c)).copied();
    let single = chars[at] == '\'';
    let q = lang.quotes();
    let alnum = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let (open, close) = if single {
        (q.open1, q.close1)
    } else {
        (q.open2, q.close2)
    };
    if single && alnum(prev) && alnum(next) {
        return q.close1.into(); // apostrophe: don't
    }
    if prev.is_some_and(|c| c.is_ascii_digit()) && !alnum(next) {
        return chars[at].into(); // inch and foot marks: 5"
    }
    let opens = match (prev, next) {
        (_, None) => false,
        (_, Some(n)) if n.is_whitespace() => false,
        (None, _) => true,
        (Some(p), _) if p.is_whitespace() || "([{/–—".contains(p) => true,
        (Some('"' | '\''), n) => alnum(n),
        _ => false,
    };
    (if opens { open } else { close }).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(runs: &[Run]) -> String {
        runs.iter().map(|r| r.text.as_str()).collect()
    }

    #[test]
    fn inline_markers_become_styled_runs() {
        let runs = inline("a **b** *c* ~~d~~ `e` f", Style::default(), Lang::En);
        assert_eq!(plain(&runs), "a b c d e f");
        assert!(runs.iter().any(|r| r.text == "b" && r.style.bold));
        assert!(runs.iter().any(|r| r.text == "c" && r.style.italic));
        assert!(runs.iter().any(|r| r.text == "d" && r.style.strike));
        assert!(runs.iter().any(|r| r.text == "e" && r.style.code));
    }

    /// One tab rule (`crate::tabs`) for the editor, the read view and the PDF.
    #[test]
    fn tabs_take_the_same_spaces_in_editor_read_view_and_pdf() {
        let src = "a\tb\n日\tc\n```\nx\ty\n\tz\n```";
        let want = crate::tabs::expand(src);
        let want: Vec<&str> = want.lines().collect();

        let editor = crate::insert::markdown_editor::MarkdownEditor::new(
            "card1".into(),
            src,
            ratatui::style::Color::Cyan,
        );
        assert_eq!(editor.input.textarea.lines(), want);

        let read: Vec<String> =
            crate::ui::markdown::MarkdownRenderer::new(src, 80, ratatui::style::Color::Cyan)
                .render()
                .lines()
                .iter()
                .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
                .collect();
        // Rows 3 and 4 are inside the code block, which the read view indents by two.
        let read: Vec<&str> = read
            .iter()
            .enumerate()
            .map(|(i, r)| match i {
                3 | 4 => r.strip_prefix("  ").unwrap(),
                _ => r.as_str(),
            })
            .collect();
        assert_eq!(read, want);

        let pdf = parse(src);
        let text: Vec<String> = pdf
            .iter()
            .filter_map(|b| match b {
                Block::Text { runs, .. } => Some(plain(runs)),
                _ => None,
            })
            .collect();
        assert_eq!(text, [want[0], want[1]]);
        assert!(pdf.contains(&Block::Code(vec![want[3].into(), want[4].into()])));
    }

    #[test]
    fn code_spans_win_and_closers_must_touch_text() {
        // Shared rules (`inline_markup`); the terminal reads the same spans.
        let runs = inline("**a `b**` c**", Style::default(), Lang::En);
        assert!(runs.iter().any(|r| r.text == "a `b**` c" && r.style.bold));
        let runs = inline("**bold `code **x**` y", Style::default(), Lang::En);
        assert!(runs.iter().all(|r| !r.style.bold));
        assert!(runs.iter().any(|r| r.text == "code **x**" && r.style.code));
        for text in ["**bold and *italic", "2 * 3 * 4", "******"] {
            let runs = inline(text, Style::default(), Lang::En);
            assert!(
                runs.iter().all(|r| r.style == Style::default()),
                "{text:?}: {runs:?}"
            );
        }
    }

    #[test]
    fn three_dots_become_an_ellipsis_except_in_code() {
        let runs = inline(
            "wait... **bold...** `a...b` x....",
            Style::default(),
            Lang::En,
        );
        assert_eq!(plain(&runs), "wait\u{2026} bold\u{2026} a...b x\u{2026}.");
        assert_eq!(plain(&inline("..", Style::default(), Lang::En)), "..");
    }

    fn quoted(text: &str, lang: Lang) -> String {
        plain(&inline(text, Style::default(), lang))
    }

    #[test]
    fn dashes_become_en_and_em_dashes() {
        // `--` en, `---` em, a spaced hyphen a spaced en dash.
        assert_eq!(quoted("a -- b", Lang::En), "a \u{2013} b");
        assert_eq!(quoted("a--b", Lang::En), "a\u{2013}b");
        assert_eq!(quoted("a --- b", Lang::En), "a \u{2014} b");
        assert_eq!(quoted("one - two", Lang::En), "one \u{2013} two");
        // Same in every language; looks through emphasis.
        assert_eq!(quoted("eins - zwei", Lang::De), "eins \u{2013} zwei");
        assert_eq!(quoted("**a** - b", Lang::En), "a \u{2013} b");
        assert_eq!(quoted("a - **b**", Lang::En), "a \u{2013} b");
    }

    #[test]
    fn dash_corner_cases_stay_literal() {
        for text in [
            "well-known and 10-20 and 2026-11-15",
            "5 - 3",
            "run --verbose or --help",
            "see https://x.com/a--b and a@b--c.de and src/a--b.rs",
            "a --> b <-- c |--:| ----",
            "-- leading and trailing --",
            "- list marker",
            "a -  b",
            "trailing -",
            "a - ",
            "a | - | b",
        ] {
            assert_eq!(quoted(text, Lang::De), text, "{text}");
        }
        // Code is never touched.
        assert_eq!(quoted("`a -- b` and `x - y`", Lang::En), "a -- b and x - y");
    }

    #[test]
    fn quotes_follow_the_language() {
        let t = "He said \"hi\" and 'bye'.";
        assert_eq!(
            quoted(t, Lang::En),
            "He said \u{201c}hi\u{201d} and \u{2018}bye\u{2019}."
        );
        assert_eq!(
            quoted(t, Lang::De),
            "He said \u{201e}hi\u{201c} and \u{201a}bye\u{2018}."
        );
        assert_eq!(
            quoted(t, Lang::Fr),
            "He said \u{ab}\u{202f}hi\u{202f}\u{bb} and \u{2018}bye\u{2019}."
        );
        assert_eq!(
            quoted(t, Lang::Es),
            "He said \u{ab}hi\u{bb} and \u{2018}bye\u{2019}."
        );
    }

    #[test]
    fn quote_corner_cases() {
        let en = |t| quoted(t, Lang::En);
        // Apostrophes, inch/foot marks, quote at the ends, nesting, brackets.
        assert_eq!(en("don't"), "don\u{2019}t");
        assert_eq!(en("5\" and 6'"), "5\" and 6'");
        assert_eq!(en("\"a\""), "\u{201c}a\u{201d}");
        assert_eq!(en("\"'a' b\""), "\u{201c}\u{2018}a\u{2019} b\u{201d}");
        assert_eq!(en("(\"a\")"), "(\u{201c}a\u{201d})");
        assert_eq!(en("dogs' toys"), "dogs\u{2019} toys");
        // Through emphasis markers; code stays straight.
        assert_eq!(en("\"**a**\" `\"b\"`"), "\u{201c}a\u{201d} \"b\"");
        assert_eq!(en("**\"a\"**"), "\u{201c}a\u{201d}");
        assert_eq!(en("\""), "\u{201d}"); // lone: nothing to open
    }

    #[test]
    fn alert_titles_are_translated() {
        let blocks = parse_doc("> [!warning]\n> x", Lang::De).blocks;
        let Block::Text { runs, .. } = &blocks[0] else {
            panic!()
        };
        assert_eq!(plain(runs), "WARNUNG");
    }

    #[test]
    fn triple_star_is_bold_italic() {
        let runs = inline("a ***b*** c", Style::default(), Lang::En);
        assert_eq!(plain(&runs), "a b c");
        assert!(
            runs.iter()
                .any(|r| r.text == "b" && r.style.bold && r.style.italic)
        );
    }

    #[test]
    fn unclosed_markers_stay_literal() {
        let runs = inline("2 * 3 and **open", Style::default(), Lang::En);
        assert!(runs.iter().all(|r| !r.style.bold));
        assert_eq!(
            plain(&inline("a ** b", Style::default(), Lang::En)),
            "a ** b"
        );
    }

    #[test]
    fn lines_classify_into_blocks() {
        let blocks = parse("# Title\n\n- one\n  - two\n3. three\n> quoted\n```\nlet x;\n```\ntext");
        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
        assert_eq!(blocks[1], Block::Blank);
        assert!(matches!(&blocks[2], Block::Text { level: 0, marker: Some(m), .. } if m == "•"));
        assert!(matches!(&blocks[3], Block::Text { level: 1, marker: Some(m), .. } if m == "◦"));
        assert!(matches!(&blocks[4], Block::Text { marker: Some(m), .. } if m == "3."));
        assert!(matches!(&blocks[5], Block::Text { quote_depth: 1, .. }));
        assert_eq!(blocks[6], Block::Code(vec!["let x;".into()]));
        assert!(matches!(&blocks[7], Block::Text { marker: None, .. }));
    }

    #[test]
    fn list_nesting_counts_indent_columns_not_bytes() {
        // U+00A0: two bytes, one column; U+3000: three bytes, two columns.
        let blocks = parse("\u{a0}- one\n\u{3000}- two");
        assert!(matches!(&blocks[0], Block::Text { level: 0, marker: Some(m), .. } if m == "•"));
        assert!(matches!(&blocks[1], Block::Text { level: 1, marker: Some(m), .. } if m == "◦"));
    }

    #[test]
    fn multiline_quote_fences_quote_the_lines_between() {
        let blocks = parse("a\n>>>\none\n\ntwo\n>>>\nb");
        assert!(matches!(&blocks[0], Block::Text { quote_depth: 0, .. }));
        assert!(matches!(&blocks[1], Block::Text { quote_depth: 1, .. }));
        assert!(matches!(&blocks[2], Block::Blank));
        assert!(matches!(&blocks[3], Block::Text { quote_depth: 1, .. }));
        assert!(matches!(&blocks[4], Block::Text { quote_depth: 0, .. }));
        assert_eq!(blocks.len(), 5);
    }

    fn alert_of(b: &Block) -> Option<(Alert, bool)> {
        match b {
            Block::Text { alert, .. } => alert.map(|a| (a.kind, a.title)),
            _ => None,
        }
    }

    #[test]
    fn citation_alert_boxes_its_run_of_quote_lines() {
        let blocks = parse("> [!tip]\n> one\n>\n> - item\nafter\n> [!note]");
        let alerts: Vec<_> = blocks.iter().map(alert_of).collect();
        assert_eq!(
            alerts,
            vec![
                Some((Alert::Tip, true)),
                Some((Alert::Tip, false)),
                Some((Alert::Tip, false)),
                Some((Alert::Tip, false)),
                None,
                Some((Alert::Note, true)),
            ]
        );
        assert!(matches!(
            &blocks[3],
            Block::Text {
                marker: Some(_),
                quote_depth: 0,
                ..
            }
        ));
    }

    #[test]
    fn code_between_quotes_ends_the_first_so_the_second_can_be_an_alert() {
        // As in the read view (`ui::markdown::classify`).
        let blocks = parse("> a\n```\ncode\n```\n> [!note]\n> body");
        let alerts: Vec<_> = blocks.iter().filter_map(alert_of).collect();
        assert_eq!(alerts, [(Alert::Note, true), (Alert::Note, false)]);
    }

    #[test]
    fn tag_only_counts_on_the_first_line_of_a_quote() {
        let blocks = parse("> text\n> [!note]\n>> [!note]\n\n>> [!tip]");
        assert!(blocks.iter().all(|b| alert_of(b).is_none()));
        assert_eq!(blocks.len(), 5);
    }

    #[test]
    fn fenced_alert_keeps_blank_lines_and_ends_at_the_fence() {
        let blocks = parse(">>> [!NOTE]\nYou should:\n\n1. one\n>>>\nafter");
        let alerts: Vec<_> = blocks.iter().map(alert_of).collect();
        assert_eq!(alerts.len(), 5);
        assert_eq!(alerts[0], Some((Alert::Note, true)));
        assert!(
            alerts[1..4]
                .iter()
                .all(|a| *a == Some((Alert::Note, false)))
        );
        assert_eq!(alerts[4], None);
        assert!(
            matches!(&blocks[3], Block::Text { marker: Some(m), quote_depth: 0, .. } if m == "1.")
        );
    }

    #[test]
    fn unknown_tags_stay_ordinary_quotes() {
        let blocks = parse("> [!bogus]\n>>> [!bogus]\nx\n>>>");
        assert!(blocks.iter().all(|b| alert_of(b).is_none()));
        assert!(matches!(&blocks[0], Block::Text { quote_depth: 1, .. }));
    }

    #[test]
    fn pipe_tables_are_one_block() {
        let blocks = parse("| a | b |\n|---|--:|\n| 1 | 2 |\nafter");
        assert!(matches!(&blocks[0], Block::Table(t) if t.rows.len() == 2 && t.cols() == 2));
        assert_eq!(blocks.len(), 2);
    }

    #[test]
    fn unterminated_fence_runs_to_the_end() {
        assert_eq!(
            parse("```\na\nb"),
            vec![Block::Code(vec!["a".into(), "b".into()])]
        );
    }
}
