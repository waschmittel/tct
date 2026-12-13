# The read view never moves characters; `>>>` opens a multiline quote

## Preview invariant

The details (read) view may restyle the Markdown source but must not change it so that characters move: the preview keeps the editor's layout and line breaks. Substituting a glyph for one of the same width is fine (pipes become box-drawing pipes, the delimiter row becomes a rule); adding, removing or shifting characters is not.

### Same line breaks

At the same text width, every source line is split into the same visual rows in both views: each row starts at the same byte and shows the same cells in the same columns (relative to the text area), continuation rows behind the same hanging indent. There is one algorithm, the editor's: the read view takes its rows from `insert::text_area_input::soft_wrap`, the vendored textarea's own soft wrap (`tui_textarea::soft_wrap`, a vendor patch) with the editor's mode and hanging indent (`syntax::line::hanging_indent`, for every line, `>>>` quotes and fences included). The width reaches both from `card_detail.rs`: the read view wraps at the inner width minus padding, the editor's area is that plus `CARET_COLS`, the column the textarea keeps for the caret.

What follows from taking the editor's rules:

- A row may end in the space before the next word even when that space lands in the caret column (a row of exactly the text width, then a space). The read view keeps the space in the row and clips it.
- Runs of spaces fill the row and continue on the next one; they are never dropped.
- A word longer than the row starts a fresh row and is split at grapheme clusters; a hyphen inside a word (`foo-bar`) is a break opportunity.
- A no-break space (U+00A0, U+2007, U+202F) never breaks; other whitespace, U+3000 included, does.
- A hanging indent applies only while it leaves two columns for text; it is not capped otherwise.

The documented exceptions: tables (re-aligned, one row per source row, never wrapped; the popup widens for them up to the terminal width, beyond which the editor soft-wraps them; line inputs share this width rule, ADR-0038) and code lines (indented by two and never wrapped, ADR-0028). A CRLF is a line break to the read view but leaves a `\r` in the editor's line (typing and pasting never put one there).

`ui::snapshot_tests::line_breaks` pins this: it renders each description of a corpus (prose with rows ending at, before and after the edge for every width, hanging indents, markup, clusters, the variants fixture, the user guide, README and the random `markdown_corpus`) through the real card-detail popup in both views at terminal widths from 12 to 130, maps the editor's rows back to source bytes (a marker highlight on every text cell) and compares the read view row by row — tables and code lines against their own rule.

## Multiline quotes

A line that is just `>>>` opens a blockquote and the next such line closes it, as in GitLab-flavored Markdown (`is_quote_fence`, `src/syntax/line.rs`; since ADR-0032 the syntax tree's `Quote` node). `citation_marker_len` excludes the fence, so the editor does not auto-continue it as a `>>>` citation.

- **Editor:** unchanged apart from the fence; lines inside are ordinary text.
- **Details view:** fences and inner lines are yellow, inner lines italic. No prefix or indent is added, so the text sits exactly where it was typed.
- **PDF** (`src/export/blocks.rs`): inner lines become quoted text blocks (`quote_depth + 1`), blank lines inside are kept.

## Considered and rejected

- **A `│ ` bar before each inner line in the preview.** Clearer, but it adds characters and shifts the text, violating the invariant.
- **Quoting inner lists/tables.** Inner lines are plain quoted text; nesting other block syntax is out of scope.
- **Porting the editor's wrap rules into the read view's own wrapper.** That wrapper is what drifted: it needed the space after a word to fit, dropped the space at every break, split a long word on the current row, never broke at U+3000 or after a hyphen and capped the indent at half the width (the editor, for its part, broke at no-break spaces — fixed in the vendor patch). A second copy of the rules drifts again; the vendor's function cannot.

## Consequences

- An unclosed `>>>` quotes the rest of the description.
- Wrapping rules live in one place, the vendored soft wrap; a change there moves both views, and `line_breaks` fails if anything else (width plumbing, glyph substitution, indent) makes them drift. Checklist items and card titles in the board view, which no soft-wrapping editor shows, keep `ui/markdown/wrap.rs`.
- Tests: `quote_fence_*` in `ui/markdown/`, `multiline_quote_*` in `export/blocks.rs`, `enter_on_quote_fence_*` in the editor, snapshot `card_detail_multiline_quote`; examples `00-showcase` and `08-lists-and-quotes`.
