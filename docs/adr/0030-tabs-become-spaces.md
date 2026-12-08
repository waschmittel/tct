# Tabs become spaces: one tab-stop rule for editor, read view and PDF

A tab in a description takes the spaces up to the next tab stop — every `tabs::TAB_WIDTH` (4) display columns from the start of its line, wide chars counting two — in the editor, the read view and the PDF alike (`src/tabs.rs`, `expand`/`expand_from`). The editor's buffer never holds a tab:

- **typed**: the Tab key inserts spaces to the next stop (`TextArea::insert_tab`, `hard_tab_indent` off, `tab_length` = `TAB_WIDTH`);
- **opened**: `TextAreaInput::from_initial` expands the text and keeps the expanded text as `original`, so opening alone is no modification and nothing is saved — a tab only turns into spaces on disk with the next real edit;
- **pasted**: expanded from the column the paste lands at (the selection's start when replacing one);
- **replaced**: Find & Replace expands a replacement at the column it ends up at (Replace All accounts for the replacements left of it on the row, as it applies them right to left).

`refresh_highlights` `debug_assert!`s the invariant after every key and paste. The read view (`MarkdownRenderer::render`) and the PDF (`blocks::parse_doc`) expand the stored text, which may still hold tabs written outside the editor (CLI, files).

**Card titles, checklist items and board, list and label names** follow the same rule, but in the domain: a `Card` or `BoardMeta` never holds a tab there. `Card::expand_tabs` and `BoardMeta::expand_tabs` run at the one parse site of each (`card_store::parse_card`, `board_store::parse_board`, so also for the old versions `git_sync` reads); `Card::new`, `BoardMeta::new` and `Label::new` expand their names; and the commands that set these texts expand theirs (`EditCardTitle`, `AddChecklistItem`, `EditChecklistItem`, `AddList`, `RenameList`, `RenameBoard`, `RenameLabel` — the latter before its merge check, so `a\tb` merges onto `a   b`). Single-line inputs cannot produce tabs (Tab and paste are ignored there).

**The CLI** shows and matches text as the other views do: `cards --show` prints the description expanded, name lookups expand the query (`lists "Pro\tj"` finds `Pro j`), and `search` (and the TUI search) matches the expanded description and query, its `--board`/`--list` filters included. The PDF's font cleanup no longer has a tab case of its own; it `debug_assert!`s that no tab reaches it.

## Why

- **The three views disagreed.** The editor drew a stored tab up to the next stop of its *wrapped row*, ratatui dropped it in the read view (so the text after it moved left, against ADR-0015), and the PDF always used four spaces.
- **Line-relative stops** are what the Tab key already inserted and what terminals and editors do; they are independent of where a line wraps, so editor and read view agree even though their wrapping is computed separately.
- **Spaces in the buffer** remove tab handling from everything downstream of it (classifier, highlights, list normalization, table reformatting), which had grown its own ad-hoc rules (`\t` counted as 4 in list indents, `\t` removed as one unnesting step).

## Considered and rejected

- **Fixed four spaces per tab (the old PDF rule).** Disagrees with the Tab key, which aligns to stops; changing that would need a vendor patch to the textarea's tab handling.
- **Keep tabs in the buffer and fix the textarea's row-relative stops.** A vendor patch to its display builder, wrap measurement and cursor mapping, for a character the editor never inserts itself.
- **Rewrite stored tabs on open.** Would turn a cursor-only session into a save (the card's `updated_at` and history would move).
- **Expand titles and names at each view, like descriptions.** Titles alone show in more than fifteen places (board, detail, dialogs, toasts, history, CLI output, PDF heading and running header, commit messages); a missed one shows the old behavior. Descriptions have two views, so there the view-side expansion is kept and the description itself stays as stored.

## Normalizing on the read path

`parse_card` changing a value is not the on-load migration ADR-0009 rules out: the file's shape is unchanged, nothing is rewritten on load, and the value means the same text. The file keeps its tabs until the card is next saved for another reason, which then writes spaces — as the description editor does on its next edit.

## Consequences

- Example `03-unicode-and-missing-glyphs` changed (`tab\there` is now `tab here`, as in the editor). Tests: `src/tabs.rs`, `markdown_editor/tests/tabs.rs`, `blocks::tests::tabs_take_the_same_spaces_in_editor_read_view_and_pdf`; for titles, items and names `card_store::tests::loading_expands_tabs_*`, `board_store::tests::loading_expands_tabs_*`, `board_editor::tests::persistence::commands_store_*`, the CLI tests `tabs_in_titles_and_checklist_items_become_spaces` and `tabs_in_names_queries_and_descriptions_are_spaces_in_the_cli`, the goldens `tabs_selector`/`tabs_board`/`tabs_detail` and `export::pdf::tests::text::tabs_in_*`.
