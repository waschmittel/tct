# A paste into a line input is one line

Since tct asks the terminal for bracketed paste (DEC 2004), a paste arrives as one `AppEvent::Paste`, not as keys. Every text input takes it:

- **Line inputs** (titles, board/list/label names, checklist items, the export dialog's path, the search query) insert it at the caret as one line (`insert::line_input::single_line`): each line break, with the whitespace around it, becomes one space, none at either end (a copied line's trailing newline vanishes); tabs expand from the column the paste lands at (ADR-0030); other control characters are dropped. The caret lands behind it, snapped to the end of a cluster the paste joined (ADR-0034). A paste never confirms.
- **One route, no opt-in.** `InsertHandler::handle_paste` defaults to pasting into `line_input_mut()`; line editors expose their `LineInput` there (the `line_input_accessors!` macro, which also feeds `line_buffer`/`line_cursor`), so a new line editor takes paste without code of its own. `Dialog::handle_paste` defaults to ignoring it; a dialog with a text input (the export dialog) overrides it. The description editor keeps its own (multi-line, ADR-0011).

## Why

Turning bracketed paste on (for the description editor, where every pasted newline was an Enter) silently broke paste everywhere else: the trait's default ignored it, and only the description editor overrode it. Before, a multi-line paste into a title typed its first line, confirmed on the newline and ran the rest as board-view keys.

## Considered and rejected

- **An override per line editor.** Ten copies, and the next editor forgets one — the bug this fixes.
- **Replaying an unhandled paste as keys.** A newline becomes Enter: it confirms, and the rest runs as commands. Filtering newlines leaves a blunter `single_line`.
- **One checklist item per pasted line.** Useful, but a change of behavior that needs a multi-command outcome; left open.
