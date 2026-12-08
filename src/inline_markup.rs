//! Inline delimiters — `***`, `**`, `~~`, `*` and `` ` `` — shared by the
//! terminal (`ui::markdown`) and the PDF (`export::blocks`), so both read the
//! same spans (ADR-0029). No nesting: a span's content is not parsed again.
//!
//! The rules follow CommonMark where it matters for prose:
//! - code spans take precedence: a delimiter inside one is text, so it can
//!   neither open nor close (`**a `b**` c**` is bold around a code span);
//! - an opening delimiter is followed, a closing one preceded, by a
//!   non-whitespace char (`2 * 3 * 4` and `**open *word` stay text); for the
//!   opener that is the char after its whole `*`/`~` run (`******` stays text);
//! - content is never empty (`****` stays text);
//! - a backtick in a run of several is text (`` ``x`` `` is no code span; tct
//!   has single-backtick code spans only);
//! - a single `*` does not close inside a longer `*` run (`*a**` stays text).

use std::ops::Range;

/// The kind of an inline span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    BoldItalic,
    Bold,
    Strike,
    Italic,
    Code,
}

/// A delimited span, as char indices: `open` and `close` are where its
/// opening and closing delimiters (`len` chars each) start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub mark: Mark,
    pub open: usize,
    pub len: usize,
    pub close: usize,
}

impl Span {
    /// The text between the delimiters.
    pub fn content(&self) -> Range<usize> {
        self.open + self.len..self.close
    }

    /// Just past the closing delimiter.
    pub fn end(&self) -> usize {
        self.close + self.len
    }
}

/// Longest first: `***` is tried before `**` before `*`.
const MARKS: [(&[char], Mark); 5] = [
    (&['*', '*', '*'], Mark::BoldItalic),
    (&['*', '*'], Mark::Bold),
    (&['~', '~'], Mark::Strike),
    (&['*'], Mark::Italic),
    (&['`'], Mark::Code),
];

/// The span opening at `chars[open]`, if any. `open` must not be inside a code
/// span (callers scan left to right and skip the spans they found).
pub fn span_at(chars: &[char], open: usize) -> Option<Span> {
    MARKS.iter().find_map(|&(delim, mark)| {
        if !chars[open..].starts_with(delim) {
            return None;
        }
        let close = match mark {
            Mark::Code => code_close(chars, open)?,
            _ => emphasis_close(chars, open, delim)?,
        };
        Some(Span {
            mark,
            open,
            len: delim.len(),
            close,
        })
    })
}

/// The closing backtick of a code span opening at `chars[open]`.
fn code_close(chars: &[char], open: usize) -> Option<usize> {
    if !lone_tick(chars, open) {
        return None;
    }
    next_lone_tick(chars, open + 1).filter(|&close| close > open + 1)
}

/// The closing `delim` of an emphasis opening at `chars[open]`.
fn emphasis_close(chars: &[char], open: usize, delim: &[char]) -> Option<usize> {
    let italic = delim == ['*'];
    if italic && chars.get(open + 1) == Some(&'*') {
        return None;
    }
    let after_run = (open..chars.len()).find(|&j| chars[j] != delim[0])?;
    if chars[after_run].is_whitespace() {
        return None;
    }
    let content = open + delim.len();
    let code = code_spans(chars, content);
    let in_code = |j: usize| code.iter().any(|&(s, e)| s <= j && j <= e);
    let in_star_run = |j: usize| chars[j - 1] == '*' || chars.get(j + 1) == Some(&'*');
    (content + 1..chars.len()).find(|&j| {
        chars[j..].starts_with(delim)
            && !chars[j - 1].is_whitespace()
            && !in_code(j)
            && !(italic && in_star_run(j))
    })
}

/// A backtick that is not part of a run of several.
fn lone_tick(chars: &[char], j: usize) -> bool {
    chars[j] == '`' && (j == 0 || chars[j - 1] != '`') && chars.get(j + 1) != Some(&'`')
}

fn next_lone_tick(chars: &[char], from: usize) -> Option<usize> {
    (from..chars.len()).find(|&j| lone_tick(chars, j))
}

/// Code spans (pairs of lone backticks, as `index of opening ..= index of
/// closing`) from `from` on, paired left to right.
fn code_spans(chars: &[char], from: usize) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut at = from;
    while let Some(open) = next_lone_tick(chars, at) {
        let Some(close) = next_lone_tick(chars, open + 1) else {
            break;
        };
        spans.push((open, close));
        at = close + 1;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every span of `text`, scanned left to right like the renderers do:
    /// `(mark, content)`.
    fn spans(text: &str) -> Vec<(Mark, String)> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            match span_at(&chars, i) {
                Some(s) => {
                    out.push((s.mark, chars[s.content()].iter().collect()));
                    i = s.end();
                }
                None => i += 1,
            }
        }
        out
    }

    fn one(mark: Mark, content: &str) -> Vec<(Mark, String)> {
        vec![(mark, content.to_string())]
    }

    #[test]
    fn each_mark_spans_its_content() {
        assert_eq!(spans("a ***b*** c"), one(Mark::BoldItalic, "b"));
        assert_eq!(spans("a **b c** d"), one(Mark::Bold, "b c"));
        assert_eq!(spans("a ~~b~~ c"), one(Mark::Strike, "b"));
        assert_eq!(spans("a *b c* d"), one(Mark::Italic, "b c"));
        assert_eq!(spans("a `b c` d"), one(Mark::Code, "b c"));
        assert_eq!(spans("` padded `"), one(Mark::Code, " padded "));
    }

    #[test]
    fn a_delimiter_inside_a_code_span_neither_opens_nor_closes() {
        assert_eq!(
            spans("**bold and `code **x**` y"),
            one(Mark::Code, "code **x**")
        );
        assert_eq!(spans("*a `b*` c"), one(Mark::Code, "b*"));
        assert_eq!(spans("~~a `~~` b"), one(Mark::Code, "~~"));
        assert_eq!(spans("**a `b` c**"), one(Mark::Bold, "a `b` c"));
        // The code span wins even when the emphasis started first.
        assert_eq!(spans("**a `b** c`"), one(Mark::Code, "b** c"));
    }

    #[test]
    fn a_closer_must_follow_non_whitespace() {
        assert_eq!(spans("**bold and *italic"), []);
        assert_eq!(spans("*a *b"), []);
        assert_eq!(spans("**a **"), []);
        assert_eq!(spans("**a ** b**"), one(Mark::Bold, "a ** b"));
    }

    #[test]
    fn an_opener_must_precede_non_whitespace() {
        assert_eq!(spans("2 * 3 * 4"), []);
        assert_eq!(spans("a ** b**"), []);
        assert_eq!(spans("* item*"), []);
    }

    #[test]
    fn empty_content_is_text() {
        assert_eq!(spans("****"), []);
        assert_eq!(spans("***"), []);
        assert_eq!(spans("******"), []);
        assert_eq!(spans("a ****** b"), []);
        assert_eq!(spans("~~~~"), []);
        assert_eq!(spans("a `` b"), []);
    }

    #[test]
    fn a_backtick_run_is_text() {
        assert_eq!(spans("`` `x`"), one(Mark::Code, "x"));
        assert_eq!(spans("``x``"), []);
        assert_eq!(spans("`a``b`"), one(Mark::Code, "a``b"));
        assert_eq!(spans("**a ``b** c"), one(Mark::Bold, "a ``b"));
    }

    #[test]
    fn a_single_star_does_not_split_a_longer_run() {
        assert_eq!(spans("*a **b** c*"), one(Mark::Italic, "a **b** c"));
        assert_eq!(spans("*a**"), []);
        // An unclosed `**` leaves its second star free to open italic.
        assert_eq!(spans("**a*"), one(Mark::Italic, "a"));
    }

    #[test]
    fn longer_marks_fall_back_to_shorter_ones() {
        assert_eq!(spans("***a**"), one(Mark::Bold, "*a"));
        assert_eq!(spans("**a*"), one(Mark::Italic, "a"));
    }

    #[test]
    fn unclosed_and_multibyte_text() {
        assert_eq!(spans("**open"), []);
        assert_eq!(spans("`open"), []);
        assert_eq!(
            spans("**日本** `ä`"),
            [(Mark::Bold, "日本".into()), (Mark::Code, "ä".into())]
        );
    }
}
