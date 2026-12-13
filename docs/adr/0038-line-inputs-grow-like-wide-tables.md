# Line inputs grow to their text like the detail popup to a wide table

The card detail popup has a width rule for tables, which never wrap: its base width, grown to the widest table line up to the terminal width minus a margin, beyond which the editor soft-wraps. Line inputs (card title, board/list/label name, checklist item) follow the same rule, in `ui::fit::fit_width`, shared by both:

- **Base**: unchanged — 50 columns in the board view and over the card detail (there also no wider than the detail popup), 40 in the board selector, capped as before on narrow terminals. Short text looks exactly as it did.
- **Growth**: when the text, a column for the caret behind it and the two borders need more, the popup grows to that, centered, up to the terminal width − 2 — over the card detail past the detail popup, as a wide table widens the popup itself. Width is the drawn width per grapheme cluster (`DisplayCol`, ADR-0034).
- **Beyond the screen**: the text scrolls horizontally as before (`caret_view`).
- It follows the live buffer: typing or pasting grows it, deleting shrinks it back.

## Why

A fixed 50-column input showed about 47 columns of a long title or checklist item, even on a wide terminal; the rest was only reachable by moving the caret. The detail popup already answered the same question for tables, so inputs reuse its rule rather than inventing a second one.

## Considered and rejected

- **Wrap onto more rows beyond the screen**, as the editor soft-wraps tables. A one-line input would need multi-row caret movement and layout in `LineInput`/`caret_view` for text that is rare and still editable by scrolling.
- **Grow from the screen-capped base everywhere** (dropping the per-site caps). Short text would then overflow the detail popup on narrow terminals, where it used to fit inside.
- **Also size for the title.** The detail popup does not size for its title either; a title too long for the border is cut as before.

Pinned by `ui::fit` unit tests and `ui::snapshot_tests::line_inputs` (every surface over a sweep of terminal widths and text lengths, plus goldens), and `clusters::the_title_popup_grows_by_drawn_cluster_width`.
