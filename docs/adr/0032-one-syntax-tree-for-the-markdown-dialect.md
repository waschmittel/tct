# One lossless syntax tree for the markdown dialect

A description is parsed once, by `src/syntax/`, into a tree of tct's own markdown dialect; every consumer reads that tree instead of finding block structure itself:

- **Read view and editor highlighting** (`ui/markdown/`): style the tree's byte ranges (`Run`, `Glyph`, `Layout`, ADR-0015/0028).
- **PDF** (`export/blocks.rs`): maps the tree's blocks to layout blocks, and its footnote nodes to notes.
- **Editor** (`insert/`): list continuation, renumbering and nesting, table navigation and reflow, the alert chord's quote, footnote jumps and renumbering, normalization — all ask the tree what surrounds the cursor.
- **Language detection** (`export/lang.rs`): reads the prose, skipping code and tables, from the tree.

The tree is **lossless**: node spans are byte ranges into the unchanged text, every line has exactly one line node, the leaves of a line tile it without gaps, and containers span their lines (line breaks included). The read view never moves characters (ADR-0015) — by construction now, since it only styles ranges of the source. Byte offsets become (row, char column) in one place, `Tree::position`; display columns only where the read view lays out hanging indents (`line::hanging_indent`; units: ADR-0034).

**Containment is explicit**: a `Code` block holds its fences and code lines; a `>>>` `Quote` (possibly an alert) holds its fences and blocks; a `Citation` run (an alert when its first line is `> [!kind]`) holds `CitationLine`s, each of which holds its title tag or the rest of its line as a heading, list item or paragraph; a `Table` holds its header, delimiter and body rows, a row its pipes and cells; a `Footnote` definition holds its first line and the blocks continuing it. Text holds inline spans (`inline_markup`, ADR-0029) and footnote references.

The grammar is the dialect as the read view has always drawn it, in this precedence: a code fence (```` ``` ```` at the line start) beats everything and runs to the next fence, through quotes; then `>>>` quote fences (a bare `>>>` closes); then citation lines; then pipe tables (a table line followed by a delimiter row, up to the first non-table line; none inside `>>>` quotes); then footnote definitions; then headings (`#`–`######` and a space, at the line start), list items (`- `, `* `, `N. ` behind any indent), blank lines and paragraphs. Line recognizers live in `syntax/line.rs` and `syntax/table.rs`, so the editor applies the same ones to the line being typed.

Tabs stay outside (ADR-0030): the tree parses what it is given; the editor buffer holds none, the read view and the PDF expand first.

## Why

The block structure used to be derived five times: by the read view's classifier, the PDF parser, the editor's list, table, alert and footnote helpers, and language detection. Each had its own idea of when a quote ends, what is code, where a table starts, how far a footnote reaches, and whether an indent is bytes or columns. Recent bugs were exactly such drift. One parser makes the consumers agree by construction; ADR-0029 did the same for inline spans.

## Considered and rejected

- **A CommonMark parser (`comrak`, `pulldown-cmark`).** It would change the dialect: indented code blocks collide with tct's three-space list nesting, lazy continuation and setext headings appear, emphasis nests. The dialect stays exactly as it behaves.
- **An AST of owned strings.** Loses positions, so the editor could not map nodes back to the cursor and the read view could not prove it keeps every character in place.
- **List containers (lists holding items holding nested lists).** No reader shows list structure: the read view and the PDF lay out each item by its own indent. The editor needs two different notions — a numbered run ends at a blank line, while nesting levels survive one (loose lists) — and computes them from the tree's `ListItem`s, which carry their marker and indent.

## Consequences

- Where the consumers disagreed, the tree decides, and the read view's behavior wins. Changes are listed in the commits that ported each consumer, with tests.
- New block syntax goes into `syntax/` (recognizer in `line.rs`, precedence in `parse.rs`) and is then projected by each consumer; new inline syntax still goes into `inline_markup` first.
- The whole description is re-parsed after every edit; that is cheap at description sizes.
- Tests: `syntax/tests.rs` (lossless/nesting invariants over `test_support::markdown_corpus()` and `MARKDOWN_VARIANTS`, an outline golden, structure cases), plus a cross-consumer test that the read view, the PDF and the editor agree on structure.
