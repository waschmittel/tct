# Text units: bytes, char columns and display columns are distinct types

A position in a line of text is counted in one of three units, and tct needs all three:

- **bytes** — what `str` indexes with: syntax-tree spans (ADR-0032), regex matches, the classifier's runs, the single-line inputs' cursor (`LineInput::cursor`), and the textarea's `custom_highlight` ranges;
- **chars** — the textarea's unit (`tui-textarea-2`): its cursor column, `CursorMove::Jump`, the count `delete_str` takes; and with it the editor's list, table, emphasis and footnote helpers;
- **display columns** — terminal cells as ratatui draws them, per grapheme cluster (wide chars and emoji sequences two, `é` one, a control char none): wrapping, hanging indents, carets and every width ratatui lays out.

They agree on ASCII and drift apart on everything else: U+00A0 is two bytes, one char, one column; U+3000 three bytes, one char, two columns; `é` as `e` + U+0301 three bytes, two chars, one column.

`src/text_units/` gives the two non-byte units their own types and is the only place they convert:

- `CharCol` — chars from the line start, or a number of chars: `count`, `of_byte`, `byte_in` (clamps to the line end), `indent`;
- `DisplayCol` — cells, or a width in cells: `of`, `indent`, `fitting_prefix`, `to_u16` (saturating), `From<u16>`; `caret_view` scrolls a one-line input (byte cursor) by columns, `truncate` cuts one-line text to a width;
- `Pos { row, col: CharCol }` — a position in the editor's text; `Tree::position` returns one;
- `Cursor` — the textarea's cursor API in these types (`pos`, `jump`, `selection`, `delete_chars`, `line_end`, `highlight`). `clippy.toml` disallows the untyped originals (`cursor`, `CursorMove::Jump`, `delete_str`, `selection_range`, `custom_highlight`) everywhere else, so the wrapper cannot be bypassed.

Arithmetic stays within a unit (`+`, `-`, `saturating_sub`, `Sum`, ordering); a conversion is a named function. Bytes stay plain `usize`: that is what `str` slicing takes, and a byte offset handed to a typed parameter does not compile. Inside a function that walks a `Vec<char>` (emphasis, table cells) indices are char columns by construction and become `CharCol` where they reach the textarea. `Card::description_cursor` stays a `(usize, usize)` pair in the file; `Pos` converts into it, not from an arbitrary pair.

## Why

The units were mixed up repeatedly, each time silently, because all three were `usize`: list indents measured in bytes and used as cursor columns (U+00A0, U+3000), the read view's hanging indent in bytes instead of columns, `CursorMove::Jump(row as u16, …)` wrapping past 65535 to an unrelated row, a text field's byte cursor drawn as a column. Each was fixed where it was found (`indent_chars`, `lead_width`, `jump`), and nothing kept the next one from happening. With types, passing a byte offset where a column is expected is a compile error, and the textarea — the boundary where most mix-ups happened — can only be reached in its own unit.

## Display width: per grapheme cluster, as ratatui draws

What reaches the terminal is ratatui's `Buffer`: `Buffer::set_stringn` and `Span::render` split text into grapheme clusters (`unicode-segmentation`), skip clusters holding a control char, and give each the width `CellWidth::cell_width` (`unicode-width`'s string width of the cluster, plus a cell per halfwidth sound mark). So `❤️` (VS16), `👍🏽`, `👨‍👩‍👧`, `🇩🇪` and `1️⃣` take two cells each, although their chars add up to 1, 4, 6, 2 and 1.

There is one measure, and it is that one. `DisplayCol::of` sums `cell_width` over the clusters (ASCII fast path), `fitting_prefix` and `caret_view` cut at cluster boundaries, the tab stops use `DisplayCol::of` (`tabs::columns`/`expand_from`), table padding (`insert/table.rs`) and the find bar's widths too. The vendored textarea gets the same function through a vendor patch (`util::cluster_width` = ratatui's `CellWidth`): its soft wrap, screen map (cursor column, Up/Down), `insert_tab` and tab display measure per cluster, so editor, read view and the terminal agree. tct depends on `unicode-segmentation` directly (one version with ratatui's in the lock) and on no `unicode-width`; `clippy.toml` disallows ratatui's per-string `Span::width`/`Line::width`/`Text::width`, which differ from what the buffer draws (control chars, sequences split across spans).

**The caret never stands inside a cluster.** One there would split it into spans, which ratatui draws at other widths (`❤` + a lone VS16 is one cell, not two), and edit half a glyph. `LineInput` steps and deletes by cluster (`next_cluster`/`prev_cluster`). In the textarea (vendor patch) `Forward`/`Back` step over whole clusters, every other move, `Jump` and search snap to the edge in the direction they moved (so repeating one always progresses), Backspace/Delete remove a whole cluster, and highlight layers (cursor, search, selection, `custom_highlight`) widen to whole clusters, so a search match on the `👩` of a family never splits it. Char columns stay the textarea's unit (`CharCol`); a cluster is just several of them that are never separated.

Tests: property tests over random strings of cluster parts (`text_units::tests`: `DisplayCol::of` equals the cells `set_stringn` and `Span::render` fill; widths add up over `fitting_prefix` steps), the vendor's `tests/clusters.rs`, and the `clusters` golden group (both views wrap the corpus without losing a cluster; the editor's and a title's caret sit on whole clusters at their measured column).

Upstream tests that pinned a cursor inside a cluster (`👪🤟🏿…`, combining marks) are adjusted in the patch.

## Considered and rejected

- **A `Byte` newtype as well.** Every `str` slice, regex match and tree span would need unwrapping; with the other two units typed, a byte offset already cannot pass for a column.
- **Newtypes on every `usize` (rows, cell indices, counts).** Rows and indices have one meaning each; mix-ups were between the three text units only.
- **Per-char widths everywhere** (the former state of `fitting_prefix`, the tab stops and the textarea): consistent with itself, but not with the terminal — `❤️` lines spilled past the edge.
- **`unicode-width`'s string width (`UnicodeWidthStr`) for whole strings** (the former `DisplayCol::of`): right for most sequences, but it counts control chars as one cell and measures across cluster edges, which ratatui never does; and a per-char prefix cut cannot agree with it.
- **Per-codepoint Backspace** (peeling `👨‍👩‍👧` one emoji at a time): leaves invisible remainders (a lone VS16 or ZWJ) and needs a cursor position inside the cluster for the next step.
- **Patching the vendored textarea to take the types.** The fork stays upstream + a small patch (`vendor/README.md`); a wrapper on our side costs nothing to maintain.
