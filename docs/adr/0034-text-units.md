# Text units: bytes, char columns and display columns are distinct types

A position in a line of text is counted in one of three units, and tct needs all three:

- **bytes** — what `str` indexes with: syntax-tree spans (ADR-0032), regex matches, the classifier's runs, the single-line inputs' cursor (`LineInput::cursor`), and the textarea's `custom_highlight` ranges;
- **chars** — the textarea's unit (`tui-textarea-2`): its cursor column, `CursorMove::Jump`, the count `delete_str` takes; and with it the editor's list, table, emphasis and footnote helpers;
- **display columns** — terminal cells as `unicode-width` measures them (wide chars two, combining marks none): wrapping, hanging indents, carets and every width ratatui lays out.

They agree on ASCII and drift apart on everything else: U+00A0 is two bytes, one char, one column; U+3000 three bytes, one char, two columns; `é` as `e` + U+0301 three bytes, two chars, one column.

`src/text_units/` gives the two non-byte units their own types and is the only place they convert:

- `CharCol` — chars from the line start, or a number of chars: `count`, `of_byte`, `byte_in` (clamps to the line end), `indent`;
- `DisplayCol` — cells, or a width in cells: `of`, `indent`, `fitting_prefix`, `to_u16` (saturating), `From<u16>`; `caret_view` scrolls a one-line input (byte cursor) by columns, `truncate` cuts one-line text to a width;
- `Pos { row, col: CharCol }` — a position in the editor's text; `Tree::position` returns one;
- `Cursor` — the textarea's cursor API in these types (`pos`, `jump`, `selection`, `delete_chars`, `line_end`, `highlight`). `clippy.toml` disallows the untyped originals (`cursor`, `CursorMove::Jump`, `delete_str`, `selection_range`, `custom_highlight`) everywhere else, so the wrapper cannot be bypassed.

Arithmetic stays within a unit (`+`, `-`, `saturating_sub`, `Sum`, ordering); a conversion is a named function. Bytes stay plain `usize`: that is what `str` slicing takes, and a byte offset handed to a typed parameter does not compile. Inside a function that walks a `Vec<char>` (emphasis, table cells) indices are char columns by construction and become `CharCol` where they reach the textarea. `Card::description_cursor` stays a `(usize, usize)` pair in the file; `Pos` converts into it, not from an arbitrary pair.

## Why

The units were mixed up repeatedly, each time silently, because all three were `usize`: list indents measured in bytes and used as cursor columns (U+00A0, U+3000), the read view's hanging indent in bytes instead of columns, `CursorMove::Jump(row as u16, …)` wrapping past 65535 to an unrelated row, a text field's byte cursor drawn as a column. Each was fixed where it was found (`indent_chars`, `lead_width`, `jump`), and nothing kept the next one from happening. With types, passing a byte offset where a column is expected is a compile error, and the textarea — the boundary where most mix-ups happened — can only be reached in its own unit.

## Display width: per string or per char

`DisplayCol::of` measures a string as ratatui draws it (`UnicodeWidthStr`), so emoji presentation and ZWJ sequences count as one glyph. `fitting_prefix` (the read view's word wrap) and the tab stops (`tabs::columns`) sum per char, as the textarea's soft wrap does, so the read view breaks lines where the editor does (ADR-0015). The two differ only for such emoji sequences; aligning them would need a vendor patch to the textarea's wrap measure.

## Considered and rejected

- **A `Byte` newtype as well.** Every `str` slice, regex match and tree span would need unwrapping; with the other two units typed, a byte offset already cannot pass for a column.
- **Newtypes on every `usize` (rows, cell indices, counts).** Rows and indices have one meaning each; mix-ups were between the three text units only.
- **Patching the vendored textarea to take the types.** The fork stays upstream + a small patch (`vendor/README.md`); a wrapper on our side costs nothing to maintain.
