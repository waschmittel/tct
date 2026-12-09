//! Card-description markdown as the blocks the PDF layout draws: the syntax
//! tree (`crate::syntax`, ADR-0032) mapped to headings, text lines (list
//! items, citations, alert boxes), code blocks, tables and footnotes, with
//! the inline runs of `inline_markup` (ADR-0029) typeset for print. Like the
//! read view, every source line stays its own visual line.

use std::ops::Range;

use unicode_width::UnicodeWidthStr;

use super::lang::Lang;
use crate::alert::Alert;
use crate::footnote;
use crate::inline_markup::{Mark, span_at};
use crate::insert::table::Table;
use crate::syntax::{Kind, ListMarker, NodeId, Tree};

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
    // Tabs as the editor and the read view show them; the private-use marker
    // chars are reserved for resolved references, so user text cannot forge one.
    let markdown = crate::tabs::expand(markdown).replace([footnote::OPEN, footnote::CLOSE], "");
    let tree = Tree::parse(&markdown);
    let notes = Notes::of(&tree);
    let mut mapper = Mapper {
        tree: &tree,
        notes: &notes,
        lang,
        blocks: Vec::new(),
    };
    for &child in tree.children(tree.root()) {
        mapper.block(child);
    }
    let mut blocks = mapper.blocks;
    // Definitions usually close the text: the blank lines that set them
    // apart must not leave a gap at its end.
    if tree.footnotes().next().is_some() {
        while blocks.last() == Some(&Block::Blank) {
            blocks.pop();
        }
    }
    let notes = notes
        .cited
        .iter()
        .map(|(def, label)| Note {
            label: label.clone(),
            lines: footnote::note_lines(&tree, *def)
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

/// The footnotes of a description: what each reference prints, and the
/// definitions in order of their first reference. Numbered notes count up
/// in that order (as on GitHub); named ones keep their name. The first
/// definition of a label wins; references in definitions stay text.
struct Notes {
    /// Byte range and marker of every reference that resolves.
    refs: Vec<(Range<usize>, String)>,
    /// Definition and marker, by first reference.
    cited: Vec<(NodeId, String)>,
}

impl Notes {
    fn of(tree: &Tree) -> Notes {
        let defs: Vec<(NodeId, &str)> = tree.footnotes().collect();
        let mut notes = Notes {
            refs: Vec::new(),
            cited: Vec::new(),
        };
        let mut numbered = 0;
        for (id, label) in tree.references().filter(|&(id, _)| !tree.in_footnote(id)) {
            let Some(&(def, def_label)) = defs.iter().find(|(_, l)| *l == label) else {
                continue;
            };
            let marker = match notes.cited.iter().find(|(d, _)| *d == def) {
                Some((_, marker)) => marker.clone(),
                None => {
                    let marker = if footnote::is_numbered(def_label) {
                        numbered += 1;
                        numbered.to_string()
                    } else {
                        def_label.to_string()
                    };
                    notes.cited.push((def, marker.clone()));
                    marker
                }
            };
            notes.refs.push((tree.span(id), marker));
        }
        notes
    }
}

/// Turns the tree into layout blocks.
struct Mapper<'a> {
    tree: &'a Tree<'a>,
    notes: &'a Notes,
    lang: Lang,
    blocks: Vec<Block>,
}

impl Mapper<'_> {
    fn block(&mut self, id: NodeId) {
        let tree = self.tree;
        match tree.kind(id) {
            Kind::Code => {
                let lines = tree.children(id).iter().copied();
                let lines = lines
                    .filter(|&c| tree.kind(c) == &Kind::CodeLine)
                    .map(|c| tree.str(c).to_string())
                    .collect();
                self.blocks.push(Block::Code(lines));
            }
            Kind::Quote { alert } => self.quote(id, *alert),
            Kind::Citation { alert: Some(kind) } => {
                // The first line holds the tag; the others their rest as a line.
                self.blocks.push(title(*kind, self.lang));
                for &line in &tree.children(id)[1..] {
                    let body = tree.children(line).last().copied();
                    let block = match body {
                        Some(body) if tree.kind(body) != &Kind::Marker => self.line(body),
                        _ => Block::Blank,
                    };
                    self.blocks.push(in_alert(block, *kind));
                }
            }
            Kind::Citation { alert: None } => {
                for &line in tree.children(id) {
                    let block = self.line(line);
                    self.blocks.push(block);
                }
            }
            Kind::Table { .. } => {
                let rows: Vec<String> = tree
                    .rows_of(id)
                    .map(|r| self.resolved(tree.span(tree.row(r))))
                    .collect();
                let table = Table::parse(&rows).expect("the tree found a delimiter row");
                self.blocks.push(Block::Table(table));
            }
            // Definitions become notes.
            Kind::Footnote { .. } => {}
            _ => {
                let block = self.line(id);
                self.blocks.push(block);
            }
        }
    }

    /// A `>>>` quote: an alert box (title line, then its lines), or its lines
    /// one quote level deeper. Code inside stays code.
    fn quote(&mut self, id: NodeId, alert: Option<Alert>) {
        let tree = self.tree;
        self.blocks.extend(alert.map(|kind| title(kind, self.lang)));
        for &child in tree.children(id) {
            let lines: Vec<NodeId> = match tree.kind(child) {
                Kind::QuoteFence | Kind::Footnote { .. } => continue,
                Kind::Code => {
                    self.block(child);
                    continue;
                }
                Kind::Citation { .. } => tree.children(child).to_vec(),
                _ => vec![child],
            };
            for line in lines {
                let block = self.line(line);
                self.blocks.push(match alert {
                    Some(kind) => in_alert(block, kind),
                    None => quoted_once_more(block),
                });
            }
        }
    }

    /// A line node (or a citation's rest) as one block.
    fn line(&self, id: NodeId) -> Block {
        let tree = self.tree;
        let runs = |range: Range<usize>| inline(&self.resolved(range), Style::default(), self.lang);
        let text = || {
            tree.child(id, &Kind::Text)
                .map_or(Vec::new(), |t| runs(tree.span(t)))
        };
        let marker = tree.child(id, &Kind::Marker);
        match tree.kind(id) {
            Kind::Heading { level } => Block::Heading {
                level: *level,
                runs: text(),
            },
            Kind::ListItem(kind) => {
                // In columns, as the editor and the read view show it (U+00A0
                // is two bytes but one column).
                let indent = tree
                    .child(id, &Kind::Indent)
                    .map_or(0, |i| tree.str(i).width());
                let marker = match kind {
                    ListMarker::Bullet(_) if indent >= 2 => "◦".to_string(),
                    ListMarker::Bullet(_) => "•".to_string(),
                    // As typed, without its space.
                    ListMarker::Numbered(_) => {
                        marker.map_or("", |m| tree.str(m)).trim_end().to_string()
                    }
                };
                Block::Text {
                    level: indent / 2,
                    marker: Some(marker),
                    quote_depth: 0,
                    alert: None,
                    runs: text(),
                }
            }
            Kind::CitationLine { depth } => {
                let rest = marker.map_or(0, |m| tree.span(m).end)..tree.span(id).end;
                Block::Text {
                    level: 0,
                    marker: None,
                    quote_depth: *depth,
                    alert: None,
                    runs: runs(rest),
                }
            }
            Kind::Paragraph => Block::text(None, text()),
            _ => Block::Blank,
        }
    }

    /// The source in `range`, each reference that resolves replaced by its
    /// marker wrapped in `OPEN`/`CLOSE` (which `inline` sets raised).
    fn resolved(&self, range: Range<usize>) -> String {
        let text = self.tree.text();
        let mut out = String::new();
        let mut at = range.start;
        let inside = self.notes.refs.iter();
        for (span, marker) in inside.filter(|(s, _)| range.start <= s.start && s.end <= range.end) {
            out.push_str(&text[at..span.start]);
            out.push(footnote::OPEN);
            out.push_str(marker);
            out.push(footnote::CLOSE);
            at = span.end;
        }
        out.push_str(&text[at..range.end]);
        out
    }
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
    while i < chars.len() {
        // A note marker's label is not markup.
        if let Some(len) = note_len(&chars[i..]) {
            i += len;
            continue;
        }
        // Same spans as the terminal read view (ADR-0029).
        if let Some(span) = span_at(&chars, i) {
            text_runs(&chars, start..i, base, lang, &mut runs);
            let content = span.content();
            let style = mark_style(span.mark, base);
            if style.code {
                runs.push(Run {
                    text: chars[content].iter().collect(),
                    style,
                });
            } else {
                // References count inside emphasis (the syntax tree's rule).
                text_runs(&chars, content, style, lang, &mut runs);
            }
            i = span.end();
            start = i;
            continue;
        }
        i += 1;
    }
    text_runs(&chars, start..chars.len(), base, lang, &mut runs);
    runs
}

/// `chars[range]` as typeset runs in `style`, each resolved reference
/// (`OPEN` marker `CLOSE`, see `Mapper::resolved`) as its raised marker.
fn text_runs(chars: &[char], range: Range<usize>, style: Style, lang: Lang, runs: &mut Vec<Run>) {
    let push = |from: usize, to: usize, runs: &mut Vec<Run>| {
        if from < to {
            runs.push(Run {
                text: typeset(chars, from, to, lang),
                style,
            });
        }
    };
    let (mut start, mut i) = (range.start, range.start);
    while i < range.end {
        let Some(len) = note_len(&chars[i..range.end]) else {
            i += 1;
            continue;
        };
        push(start, i, runs);
        let label: String = chars[i + 1..i + len - 1].iter().collect();
        runs.push(Run {
            text: note_marker(&label),
            style: Style { sup: true, ..style },
        });
        i += len;
        start = i;
    }
    push(start, range.end, runs);
}

/// Length of the resolved reference (`OPEN` marker `CLOSE`) `chars` start with.
fn note_len(chars: &[char]) -> Option<usize> {
    if chars.first() != Some(&footnote::OPEN) {
        return None;
    }
    chars
        .iter()
        .position(|&c| c == footnote::CLOSE)
        .map(|close| close + 1)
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

    /// The plain text of every text block.
    fn texts(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .filter_map(|b| match b {
                Block::Text { runs, .. } => Some(plain(runs)),
                _ => None,
            })
            .collect()
    }

    /// The raised runs (footnote references) of every text block.
    fn sups(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .flat_map(|b| match b {
                Block::Text { runs, .. } => runs.clone(),
                _ => Vec::new(),
            })
            .filter(|r| r.style.sup)
            .map(|r| r.text)
            .collect()
    }

    fn notes(doc: &Doc) -> Vec<(&str, Vec<String>)> {
        doc.notes
            .iter()
            .map(|n| (n.label.as_str(), n.lines.iter().map(|l| plain(l)).collect()))
            .collect()
    }

    #[test]
    fn notes_follow_the_first_reference_and_definitions_leave_the_body() {
        let doc = parse_doc(
            "x[^b] y[^a] z[^b]\n\n[^a]: A\n[^b]: B  \nmore\n[^unused]: U\n",
            Lang::En,
        );
        // The blank line before the definitions goes with them.
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(texts(&doc.blocks), ["x[b] y[a] z[b]"]);
        assert_eq!(sups(&doc.blocks), ["[b]", "[a]", "[b]"]);
        assert_eq!(
            notes(&doc),
            [
                ("b", vec!["B".into(), "more".into()]),
                ("a", vec!["A".into()])
            ]
        );
    }

    #[test]
    fn numbered_notes_count_up_by_first_reference_and_named_ones_keep_their_name() {
        let doc = parse_doc(
            "a[^7] b[^x] c[^3] d[^7]\n\n[^3]: three\n[^7]: seven\n[^x]: ex",
            Lang::En,
        );
        assert_eq!(sups(&doc.blocks), ["[1]", "[x]", "[2]", "[1]"]);
        let labels: Vec<&str> = notes(&doc).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, ["1", "x", "2"]);
        assert_eq!(notes(&doc)[0].1, ["seven"]);
        assert_eq!(notes(&doc)[2].1, ["three"]);
    }

    #[test]
    fn unresolved_references_and_code_stay_literal() {
        let doc = parse_doc("a[^1] `b[^2]`\n```\nc[^2]\n```\n[^2]: n", Lang::En);
        assert_eq!(texts(&doc.blocks), ["a[^1] b[^2]"]);
        assert!(doc.blocks.contains(&Block::Code(vec!["c[^2]".into()])));
        assert!(doc.notes.is_empty());
    }

    #[test]
    fn duplicate_definitions_first_wins_and_forged_markers_are_stripped() {
        let doc = parse_doc(
            &format!(
                "a[^x]{}9{}\n[^x]: first\n[^x]: second",
                footnote::OPEN,
                footnote::CLOSE
            ),
            Lang::En,
        );
        assert_eq!(notes(&doc), [("x", vec!["first".into()])]);
        assert_eq!(texts(&doc.blocks), ["a[x]9"]);
        assert_eq!(sups(&doc.blocks), ["[x]"]);
    }

    /// A reference inside emphasis is raised like any other, keeps the
    /// emphasis, and no marker char reaches a run.
    #[test]
    fn references_inside_emphasis_are_raised() {
        let doc = parse_doc(
            "**word[^1]** *it[^n]* ~~gone[^1]~~ ***both[^n]*** `c[^1]`\n\n[^1]: one\n[^n]: en",
            Lang::En,
        );
        assert_eq!(texts(&doc.blocks), ["word[1] it[n] gone[1] both[n] c[^1]"]);
        assert_eq!(sups(&doc.blocks), ["[1]", "[n]", "[1]", "[n]"]);
        let Block::Text { runs, .. } = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks[0]);
        };
        let style = |text: &str| runs.iter().find(|r| r.text == text).unwrap().style;
        assert!(style("word").bold && !style("word").sup);
        let marks: Vec<Style> = runs
            .iter()
            .filter(|r| r.style.sup)
            .map(|r| r.style)
            .collect();
        assert!(
            marks[0].bold && marks[1].italic && marks[2].strike,
            "{marks:?}"
        );
        assert!(marks[3].bold && marks[3].italic, "{marks:?}");
        assert!(style("c[^1]").code && !style("c[^1]").sup);
        let forged = |r: &Run| r.text.contains([footnote::OPEN, footnote::CLOSE]);
        assert!(!runs.iter().any(forged), "{runs:?}");
    }

    #[test]
    fn text_without_footnotes_keeps_its_blank_lines() {
        let doc = parse_doc("a\n\nb\n", Lang::En);
        assert_eq!(doc.blocks.len(), 3);
        assert_eq!(doc.blocks[1], Block::Blank);
    }

    #[test]
    fn a_definition_between_quote_lines_ends_the_quote_as_in_the_read_view() {
        // The read view sees two quotes here, so the second can be an alert.
        let blocks = parse("> a\n[^1]: note\n> [!tip]\n> b");
        let alerts: Vec<_> = blocks.iter().filter_map(alert_of).collect();
        assert_eq!(alerts, [(Alert::Tip, true), (Alert::Tip, false)]);
    }
}
