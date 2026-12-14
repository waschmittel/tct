# Find and footnote notes in the focus view, without a cursor

The focus view (ADR-0039) stays a reader: it gets no cursor. Find's current match is its only marker of a place; footnotes need no place at all.

- **Find** (`/`, `Ctrl+F`): the editor's bar (ADR-0025) without Replace — the same `FindState`, defaults (regex, case-insensitive), chips (`[Aa]` `Alt+C`/`F4`, `[.*]` `Alt+X`/`F5`, `Tab` cycles), `Enter`/`↓`/`F3` next, `Shift+Enter`/`↑`/`Shift+F3` previous, status `1/3` / `0/0` / `invalid`; docked above the hint at the text width. The query and options are remembered while the view is open.
- **What is searched**: the text the view lays out (`Rendered::texts`: the source with tabs expanded, tables re-aligned), so glyph substitutes are found as typed (`|`, `[!NOTE]`). Matches are marked where they are drawn (`Rendered::cells`: across wrapped rows, behind hanging and code indents) — all in the editor's search style (`bg Blue`), the current one `bg Yellow` (where the editor's cursor would sit). Only in the viewport: the fringes stay unmarked, as the editor's.
- **Scrolling**: opening searches from the viewport's top; the current match scrolls into view as little as needed, as the editor's viewport follows its cursor. The render applies it (`FocusView::apply_reveal`), since only it knows the viewport the bar and the notes leave — as it applies the editor's heading jump (`scroll_to_cursor`). Any other move drops the pending reveal.
- **`Esc` in steps**: in the bar it closes the bar and keeps the marks, which `n`/`N` (also `F3`/`Shift+F3`) step through; the next `Esc` unmarks them, the one after closes the view. With nothing marked, `n`/`N` repeat the last search from the viewport's top; with nothing searched, they say "No matches".
- **Notes**: the footnotes referenced in the viewport show at the bottom, under a 20-column rule, as the read view draws their definitions — as a printed page puts its notes (the PDF does, ADR-0017). Once each, in the order first referenced; not when the definition is wholly in view; a reference without a definition has none. At most a third of the body, cut with `…`; none where that leaves no note row. Viewport and notes depend on each other: the strip only grows while they settle, so the layout ends and no note is missing.

## Why

The focus view is for long descriptions. Searching one meant opening the editor; reading a footnote meant scrolling to the end and back.

## Considered and rejected

- **A line cursor** for find and footnote jumps: a second marker to keep in view, keys to move it, and something on screen while reading. The current match does for Find what a cursor would; notes need no target.
- **Jumping to a footnote and back**: needs a target (which reference?) — a cursor or a reference picker — and a way back. Showing the notes needs neither.
- **Searching the rendered rows**: misses matches across wrapped rows and finds box pipes rather than `|`.
- **Marks in the fringes**: the editor's fringes show none; marked dim rows draw the eye out of the viewport.
- **A fixed notes area**: rows lost whenever no note is referenced, which is most of the time.
- **Notes in the focus editor**: it shows the source, definitions are where they were written, and `Ctrl+N` jumps between reference and definition.

## Consequences

- `FindState::search`/`step`/`matches_in` work over plain lines; the editor's `refresh`/`next_match`/`prev_match` wrap them with its textarea.
- `Rendered` keeps each source line's laid-out text and each visual line's origin (byte, column); `cells` maps a byte range to columns.
- `FocusView.reading` is a `Cell`, as the render may move it.
- Tests: `focus::tests` (find, reveal, `ViewOutline::notes`), `ui::markdown::tests::cells_map_source_bytes_to_the_columns_they_are_drawn_at`, `markdown_editor::tests::find::find_state_searches_plain_lines`, `snapshot_tests::focus` (`snapshot_focus_view_find*`, `focus_view_find_options`, `snapshot_focus_view_footnotes`, any size with bar and notes).
