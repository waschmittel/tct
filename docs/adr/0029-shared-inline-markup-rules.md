# Inline markup: one matcher for terminal and PDF, CommonMark-like delimiter rules

`***`, `**`, `~~`, `*` and `` ` `` spans are found by one function, `inline_markup::span_at`, used by the terminal (`ui/markdown/inline.rs`, i.e. read view and editor highlighting) and the PDF (`export/blocks.rs::inline`). Its rules follow CommonMark where it matters for prose, without nesting (a span's content is not parsed again):

- **Code spans take precedence**: a delimiter inside a code span neither opens nor closes (`**a `b**` c**` is bold around a code span; in `**x `y **z**`` the code span wins).
- **Delimiters must touch text**: an opener is followed by non-whitespace (after its whole `*`/`~` run), a closer is preceded by non-whitespace (`2 * 3 * 4`, `**open *word` and `******` stay text).
- **Content is never empty** (`****` stays text).
- **Backtick runs are text**: tct has single-backtick code spans only; a backtick next to another is literal.
- **A single `*` does not close inside a longer `*` run** (`*a**` stays text); it may open right after another `*` (`**a*` is `*` + italic `a`, as in CommonMark).

## Why

1. **The two parsers had drifted.** Both scanned left to right for the first matching delimiter, but differed in details (the PDF required non-empty content and did not fall back from `***` to `**`; the terminal did). The same text could render differently in the preview and the PDF. One matcher makes them agree by construction, like `footnote.rs` does for footnotes.
2. **Real text hit the old rules.** A closing `**` inside a later code span closed the bold (`**bold and `code **x**``), and an unclosed `**` let its second `*` pair with a later word-initial `*` (`**bold and *italic` italicized "bold and "); `2 * 3 * 4` became italic.

## Considered and rejected

- **A full CommonMark inline parser (`pulldown-cmark`).** Does not know tct's dialect (footnote markers in the PDF, `[^x]` styling in the terminal) and nests spans, which the terminal's same-width styling (ADR-0015) and the PDF's run model would need reworking for.
- **Full delimiter-run flanking rules (punctuation cases, `_`).** tct only uses `*`, so "touches text" covers the cases that occur in prose.

## Consequences

- Edge cases changed in both views and the PDF (example `12-markdown-oddities`); module tests in `src/inline_markup.rs`, plus `code_spans_win_and_closers_must_touch_text` in both parsers.
- New inline syntax goes into `inline_markup` first.
