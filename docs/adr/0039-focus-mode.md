# Focus mode: read and write a description full screen

A card's description can be read and edited full screen, without board or frame (Find and footnote notes in the focus view: ADR-0040):

- **Focus view** (`z` in the board view and card detail): a base mode, `AppMode::Focus`, with its state on `App.focus` (`src/focus.rs`) and its own `KEYMAP` (`input/focus_input.rs`). The description is rendered like the read view; `Esc` returns to where it was opened. `e` always opens the focus editor at the reading line; leaving the editor returns to the view at the editor's cursor line. The view holds its card by id: a reload (which keeps the selection by position) reselects it, and the view closes when the card is gone or archived.
- **Focus editor**: the same `MarkdownEditor`, drawn full screen when the board setting `focus_editor` is on (`E`). The layout is captured on the handler when it opens, so a reload cannot switch it mid-edit.

## Layout (`ui/focus/`)

- Row 0: the card title (accent, bold) and the paste-mode badge on the right; toasts may cover its end, as in the board view. Last row: the help hint (`F1 / Ctrl+H:help` in the editor, `?:help` in the view), bottom left one column in, mirroring the title. The Find bar docks above it at the text width.
- The text column is centered, as wide as the detail popup's text without its 80 % cap: `min(WRAP_WIDTH, width − 2·3)`, grown to the widest table. From about 105 columns up the lines break exactly as in the popup.
- A scroll bar (thumb only, `DarkGray`) at the terminal's right edge whenever the text overflows; it follows the viewport, not the cursor.

## Overscroll: a three-row margin (M1)

Three **fringe** rows above and below the viewport. The cursor never enters them. Mid-document they show the neighbouring text, dimmed in three steps toward black (lightest next to the viewport, strongest outermost); at the document's start or end they are empty, which is the overscroll. Dimmed always means "more text", empty always means "end", and the text being typed into is never dimmed.

The textarea renders only the band between the fringes, so its own scrolling yields the margin; tct draws the fringe rows itself with `ui::markdown::EditorRows`, the editor's rows laid out and colored as the textarea draws them. On short terminals the fringes shrink (3 → 2 → 1 → 0 rows each) so the viewport keeps at least three rows (`MIN_VIEWPORT`); two fringe rows are light and strong, a single one medium.

## Dimming assumes a dark background

`TermCaps::dim` blends foreground (and a set background) toward black: `Dim::Light` keeps 60 %, `Medium` 40 %, `Strong` 22 %; the default foreground counts as light gray. On 256-color terminals the blended RGB is quantized as usual; the Linux console has two levels only: `Light` and `Medium` are the half-bright (DIM) attribute, `Strong` is `DarkGray`.

## Headings: PgUp/PgDn, the outline and `Ctrl+O`

Every heading is a stop, whatever its level (`src/outline.rs`). `PgDn` goes to the next heading, past the last to the end; `PgUp` to the start of the current section if below its heading, else to the previous heading, before the first to the start. In the editor the cursor lands after the `#` marker and the heading goes to the top of the viewport; `Shift` selects to it. Without headings `PgUp`/`PgDn` scroll a page as before; `Ctrl+PgUp`/`PgDn` always do. This holds in the focus editor, the focus view (also `[`/`]`) **and the popup description editor**; the card detail's read view keeps `PgUp`/`PgDn` as scrolling.

`Ctrl+O` (also `o` in the view) opens the outline as a navigator: `↑`/`↓` and `PgUp`/`PgDn` jump, `Enter`/`Esc`/`Ctrl+O` close it (`Esc` does not leave the editor), any other key closes it and acts. It is the fallback where `PgUp`/`PgDn` do not arrive (Terminal.app scrolls its own buffer; Mac laptops need `Fn`).

The **outline** (the description's table of contents; `toc` in code) lists document-level headings only (not in citations, quotes, footnotes or code), markup and footnote references stripped, indented two columns per level, 16 to 32 columns wide; the current heading in accent and bold, its ancestors bold. No headings, no outline.

- **Pinned** (board setting `toc_pinned`): beside the text. The text stays centered when the outline fits left of it (from about 120 columns at an 80-column text, more for a wide outline); otherwise the outline and the text are centered *together*, the text moving right, which fits from about 102 columns. Narrower, it pops up over the text while jumping.
- **Popping up**: a panel over the left side while the navigator is open, and — only when the outline is pinned but has no room beside the text — for two seconds after a heading jump (`outline::PEEK_TTL`, `TocPeek::pops_up`). An unpinned outline stays out of the way when jumping: it shows only on request (`Ctrl+O`). The panel is ended by a dashed separator (`┊`, dark gray `Rgb(70,70,70)`; `│` in `DarkGray` on the Linux console, whose font has no dashed line). The outline is focus mode's own: the popup description editor never shows one — `Ctrl+O` does nothing there — though `PgUp`/`PgDn` jump between headings in it too.
- It scrolls like the text: in the text's viewport rows, the current heading kept in them and moving as little as possible (as the editor's viewport follows its cursor), with the fringe rows around them showing the headings beyond, dimmed alike — empty past either end, the overscroll. A panel spans the body; its list keeps to those rows.
- A thumb-only scroll bar (`DarkGray`) beside the viewport rows when the outline is taller than them: in the gap column right of a pinned outline, inside the panel.

Pinning is a focus-mode key only: `t` or `F2` in the focus view; `F2`, or `t` while the `Ctrl+O` navigator is open (it stays open, so the change is seen), in the focus editor. The popup editor ignores `F2` and `Ctrl+O`. The editor applies the setting through `InsertOutcome::Apply(Command)`: the command is applied, the handler stays open and nothing counts as saved.

## Board settings

`focus_editor` and `toc_pinned` are additive `#[serde(default)]` fields of `BoardMeta` (format version stays 1), set by `Command::SetFocusEditor`/`SetTocPinned` and committed to git as "settings changed", like the date toggles: per board and shared by everyone who uses it.

## Why

Long descriptions — specs, runbooks — are cramped in an 80 % popup over the board, and navigating them line by line is slow. A full screen with the popup's line breaks, the outline of the text and heading jumps makes them readable and writable without a second rendering path: the view is the read view, the editor is the description editor.

## Considered and rejected

- **M2, overscroll at the ends only**: the cursor may reach every row, and the view scrolls two rows past an end. Mid-document the dimmed edge rows would also be edit rows — typing into dim text, or rows undimming as the cursor enters (flicker).
- **M3, free scrolling** (vim's `Ctrl+E`/`Ctrl+Y`): the same problem plus keys, state and a cursor that can leave the screen, for little gain in a keyboard-only app.
- **The vendor textarea draws the margin** (scroll range −2…last+2, rows dimmed afterwards): patches its scroll logic and `u16` math instead of adding accessors.
- **Asking the terminal for its background (OSC 11)** to dim toward it: a synchronous round trip with a timeout before the event loop, no answer from the Linux console and some tmux setups, and a reply that can interleave with early key input. A possible later step for light themes.
- **`Ctrl+1`/`Ctrl+2` as fallback heading keys**: in the legacy keyboard encoding `Ctrl+1` arrives as a plain `1` (typed into the text) and `Ctrl+2` as NUL; browsers (the web image) switch tabs on them. They would need the kitty keyboard protocol, which changes how every key is reported. `Ctrl+↑`/`↓` (macOS Mission Control), `Alt+↑`/`↓` (no modifiers on the Linux console; table row swap) and `F7`/`F8` were weaker too.
- **The popup's width rule unchanged** (with its 80 % cap): wastes a fifth of a narrow terminal for nothing.
- **An outline with its own height and a margin** (the current heading kept three entries off its edges, over the viewport and the lower fringe): it did not line up with the text and scrolled by other rules; the fringes give the context the margin gave.

## Consequences

- The vendor patch adds `TextArea::viewport_top_row`/`set_viewport_top_row`: a heading jump sets a `scroll_to_cursor` flag the next render applies, since only the render knows the wrap width; the scroll bar reads the viewport's top row.
- The fringe rows are drawn by tct, not the textarea, so `EditorRows` must lay out and color every row exactly as the textarea does — pinned by `ui::markdown::tests::editor_rows_match_what_the_textarea_draws` over the markdown corpus.
- The outline panel expires by time: `App::on_tick` calls `InsertHandler::tick`; tests pass the clock.
- `AppMode::Focus` is a base mode with companion state `App.focus`, checked by `enforce_mode_invariants`; the overlays (editor, help, dialogs) return to it via `remember_return_mode`.
- A new "Focus View" help page; the description editor's page is rebalanced (list keys moved into Edit, a new Headings section, some rows merged) and the help overlay drops its blank lines between sections when a column is taller than the screen allows (`ui::compact`).
- The editor's help page is hand-written (ADR-0011), so `insert::markdown_editor::tests::help::every_key_the_editor_handles_is_on_its_help_page` presses every key a terminal can send (Ctrl/Alt letters, F-keys, navigation keys with modifiers, Tab/Enter/Esc, …) in several contexts and fails when the editor acts differently from the plain textarea on a key the page does not name; clipboard keys are checked by name only (pressing them would read the real clipboard). A new editor key needs a help row.
- Tests: `snapshot_tests::focus` (text and style goldens, 256-color and Linux console tiers for the fringes), `outline::tests`, `focus::tests`, `input::focus_input::tests`, `markdown_editor::tests::headings`.
